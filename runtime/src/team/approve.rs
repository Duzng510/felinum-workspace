//! Was this handoff decided, and as what? One record of the operator's answer, read by whoever dispatches.
//!
//! A grant is keyed by the plan's revision rather than by card alone: `revision` is now the digest the plan's
//! own bytes prove, and `plan_id` is inside that digest, so no other plan can arrive carrying an approval
//! (`docs/tasks/T012-handoff-approval.md`). What the ledger does *not* hold is a card's fate once approved —
//! dispatch, leases and cost ceilings are T013, T030 and T035.

use std::collections::BTreeSet;

use protocol::{HandoffCard, TeamPlanDag, Verdict};

/// The answers given about one revision of one plan.
#[derive(Debug, Clone)]
pub struct Ledger {
    revision: String,
    /// The environment names the session's driver actually received. A card may only ask for these.
    env_granted: BTreeSet<String>,
    cleared: BTreeSet<String>,
    refused: BTreeSet<String>,
}

impl Ledger {
    /// A ledger for `plan`, whose cards may only ask for names in `env_granted` — the resolved child
    /// environment, not the sidecar's own.
    pub fn new<N: AsRef<str>>(
        plan: &TeamPlanDag,
        env_granted: impl IntoIterator<Item = N>,
    ) -> Self {
        Self {
            revision: plan.revision.clone(),
            env_granted: env_granted
                .into_iter()
                .map(|name| name.as_ref().to_string())
                .collect(),
            cleared: BTreeSet::new(),
            refused: BTreeSet::new(),
        }
    }

    /// The revision these answers were given against. A plan that states another one voids all of them.
    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// The batch answer: one nod for the whole revision. A card the operator already answered keeps that
    /// answer — a second nod must not quietly turn a no into a yes. Cards that reach past their unit stay
    /// in here and still report `OutsideScope`: a nod is about the plan, and the plan does not cover them.
    pub fn approve_plan(&mut self, cards: &[HandoffCard]) {
        self.answer_batch(cards, true);
    }

    /// The batch refusal. Every unit downstream reports `Blocked` instead of asking the operator twice for
    /// work that was already answered.
    pub fn deny_plan(&mut self, cards: &[HandoffCard]) {
        self.answer_batch(cards, false);
    }

    fn answer_batch(&mut self, cards: &[HandoffCard], yes: bool) {
        for card in cards {
            if !self.is_answered(&card.card_id) {
                self.answer(&card.card_id, yes);
            }
        }
    }

    /// One card, one answer. Changing the answer is allowed; forgetting that one was given is not.
    pub fn answer(&mut self, card_id: &str, yes: bool) {
        if yes {
            self.refused.remove(card_id);
            self.cleared.insert(card_id.to_string());
        } else {
            self.cleared.remove(card_id);
            self.refused.insert(card_id.to_string());
        }
    }

    /// Did the operator answer this card at all? An unanswered card must never reach a driver, and the
    /// caller that renders a question needs this to ask each card once.
    pub fn is_answered(&self, card_id: &str) -> bool {
        self.cleared.contains(card_id) || self.refused.contains(card_id)
    }

    /// What the operator's answer means for `card`, given the plan and the whole batch it was offered in.
    pub fn verdict(
        &self,
        plan: &TeamPlanDag,
        cards: &[HandoffCard],
        card: &HandoffCard,
    ) -> Verdict {
        if plan.validate().is_err() || plan.revision != self.revision {
            return Verdict::VoidRevision;
        }
        if !self.is_answered(&card.card_id) {
            return Verdict::Undecided;
        }
        if self.refused.contains(&card.card_id) {
            return Verdict::Denied;
        }
        if self.waiting_on_a_refusal(plan, cards, card) {
            return Verdict::Blocked;
        }
        if plan.covers(card).is_err() {
            return Verdict::OutsideScope;
        }
        if card
            .env_allowlist
            .iter()
            .any(|name| !self.env_granted.contains(name))
        {
            return Verdict::EnvNotGranted;
        }
        Verdict::ApprovedRevision
    }

    /// The cards this ledger may hand to a driver, in the order the plan says they may run.
    pub fn dispatchable<'a>(
        &self,
        plan: &TeamPlanDag,
        cards: &'a [HandoffCard],
    ) -> Vec<&'a HandoffCard> {
        let mut runnable: Vec<&HandoffCard> = cards
            .iter()
            .filter(|card| self.verdict(plan, cards, card) == Verdict::ApprovedRevision)
            .collect();
        // A plan with a cycle approves nothing, so the only order that can be needed here is one that
        // exists.
        let order = plan.order().unwrap_or_default();
        runnable.sort_by_key(|card| {
            (
                order
                    .iter()
                    .position(|unit| *unit == card.unit_id)
                    .unwrap_or(order.len()),
                card.card_id.clone(),
            )
        });
        runnable
    }

    /// Is a unit this card waits behind refused outright? Only a unit the batch carries counts: a unit
    /// nobody offered a card for is not a unit somebody turned down.
    fn waiting_on_a_refusal(
        &self,
        plan: &TeamPlanDag,
        cards: &[HandoffCard],
        card: &HandoffCard,
    ) -> bool {
        let mut waiting: Vec<String> = Vec::new();
        if let Some(unit) = plan.unit(&card.unit_id) {
            waiting.extend(unit.depends_on.iter().cloned());
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        while let Some(unit_id) = waiting.pop() {
            if !seen.insert(unit_id.clone()) {
                continue;
            }
            let carried: Vec<&HandoffCard> = cards
                .iter()
                .filter(|other| other.unit_id == unit_id)
                .collect();
            if !carried.is_empty()
                && carried
                    .iter()
                    .all(|other| self.refused.contains(&other.card_id))
            {
                return true;
            }
            if let Some(unit) = plan.unit(&unit_id) {
                waiting.extend(unit.depends_on.iter().cloned());
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{CostCap, Egress, Jail, Lane, Lease, LeaseMode, PlanUnit, Scope};

    const GRANTED: &[&str] = &["PATH", "HOME", "XDG_CACHE_HOME"];

    fn scope(write: &[&str], read: &[&str]) -> Scope {
        Scope {
            write: write.iter().map(|path| (*path).to_string()).collect(),
            read: read.iter().map(|path| (*path).to_string()).collect(),
        }
    }

    /// A plan of `units` linear units: `u-00` has no premise and every later one waits on the unit before
    /// it, so a refusal anywhere upstream is visible downstream.
    fn plan(units: usize) -> TeamPlanDag {
        let mut dag = TeamPlanDag {
            plan_id: "plan-t012".to_string(),
            revision: String::new(),
            units: (0..units)
                .map(|index| PlanUnit {
                    unit_id: format!("u-{index:02}"),
                    objective: format!("unit {index}"),
                    depends_on: if index == 0 {
                        vec![]
                    } else {
                        vec![format!("u-{:02}", index - 1)]
                    },
                    scope: scope(&[&format!("docs/u{index}.md")], &[]),
                })
                .collect(),
        };
        dag.revision = dag.digest();
        dag
    }

    /// A card whose scope is exactly its unit's, so coverage is not what a test is measuring.
    fn card(card_id: &str, unit_id: &str, plan: &TeamPlanDag) -> HandoffCard {
        let unit = plan.unit(unit_id).expect("the unit is in the plan");
        HandoffCard {
            card_id: card_id.to_string(),
            unit_id: unit_id.to_string(),
            plan_revision: plan.revision.clone(),
            backend: "acp:opencode".to_string(),
            lane: Lane::External,
            jail: Jail::NonEnforced,
            egress: Egress::ProviderManaged,
            scope: unit.scope.clone(),
            lease: Lease {
                mode: LeaseMode::SingleWriter,
                paths: unit.scope.write.clone(),
            },
            env_allowlist: vec!["HOME".to_string(), "PATH".to_string()],
            cap: CostCap {
                seconds: Some(600),
                tokens: None,
                credits: None,
            },
        }
    }

    fn batch(plan: &TeamPlanDag, units: usize) -> Vec<HandoffCard> {
        (0..units)
            .map(|index| card(&format!("card-{index:02}"), &format!("u-{index:02}"), plan))
            .collect()
    }

    fn ledger(plan: &TeamPlanDag) -> Ledger {
        Ledger::new(plan, GRANTED)
    }

    #[test]
    fn one_nod_at_plan_level_clears_every_card_inside_it() {
        let plan = plan(40);
        let mut cards = batch(&plan, 40);
        // The plan file listed them newest-first: only the plan's own dependency order may decide which
        // unit runs first.
        cards.reverse();
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        let runnable = ledger.dispatchable(&plan, &cards);
        assert_eq!(
            runnable.len(),
            40,
            "the batch answer answered each card once"
        );
        assert_eq!(
            runnable.first().map(|card| card.card_id.as_str()),
            Some("card-00"),
            "the batch runs in plan order, not the order the file listed"
        );
        assert_eq!(
            runnable.last().map(|card| card.card_id.as_str()),
            Some("card-39")
        );
    }

    #[test]
    fn a_card_reaches_no_driver_without_a_recorded_decision() {
        let plan = plan(3);
        let cards = batch(&plan, 3);
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        let stranger = card("card-99", "u-02", &plan);
        assert_eq!(
            ledger.verdict(&plan, &cards, &stranger),
            Verdict::Undecided,
            "a card nobody answered is not a card somebody approved"
        );
        assert!(
            ledger
                .dispatchable(&plan, std::slice::from_ref(&stranger))
                .is_empty(),
            "an unanswered card must not be handed to a driver"
        );
        assert_eq!(ledger.dispatchable(&plan, &cards).len(), 3);
    }

    #[test]
    fn a_denied_unit_blocks_everything_behind_it() {
        let plan = plan(4);
        let cards = batch(&plan, 4);
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        ledger.answer("card-01", false);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::ApprovedRevision
        );
        assert_eq!(ledger.verdict(&plan, &cards, &cards[1]), Verdict::Denied);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[2]),
            Verdict::Blocked,
            "u-02 waits on the refused u-01"
        );
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[3]),
            Verdict::Blocked,
            "the block reaches through the unit that was only blocked itself"
        );
        assert_eq!(
            ledger.dispatchable(&plan, &cards).len(),
            1,
            "only the card with nothing refused upstream runs"
        );
    }

    #[test]
    fn a_unit_the_batch_carries_no_card_for_is_nobody_s_refusal() {
        let plan = plan(3);
        let cards = vec![card("card-02", "u-02", &plan)];
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::ApprovedRevision,
            "u-00 and u-01 were never offered, so nothing upstream was turned down"
        );
    }

    #[test]
    fn a_wider_card_asks_again_and_a_narrower_one_does_not() {
        let mut plan = plan(2);
        plan.units[1].scope.read.push("docs/SPEC.md".to_string());
        plan.revision = plan.digest();
        let mut cards = batch(&plan, 2);
        cards[0].scope.read.push("xtask/src/laws.rs".to_string());
        let mut narrower = card("card-01-narrow", "u-01", &plan);
        narrower.scope = scope(&["docs/u1.md"], &[]);
        cards.push(narrower.clone());
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::OutsideScope,
            "a nod covers the plan, not a path the plan never named"
        );
        assert_eq!(
            ledger.verdict(&plan, &cards, &narrower),
            Verdict::ApprovedRevision,
            "asking for less than the unit was approved for is the normal case, not a second question"
        );
    }

    #[test]
    fn an_edit_to_the_plan_voids_the_approval_it_was_built_on() {
        let plan = plan(2);
        let cards = batch(&plan, 2);
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::ApprovedRevision
        );

        let mut edited = plan.clone();
        edited.units[0].objective = "same unit, different work".to_string();
        edited.revision = edited.digest();
        assert_eq!(
            ledger.verdict(&edited, &cards, &cards[0]),
            Verdict::VoidRevision,
            "a re-stamped plan is a different revision than the one that was nodded"
        );

        let mut forged = plan.clone();
        forged.units[1].scope.write = vec!["xtask/src/laws.rs".to_string()];
        assert_eq!(
            ledger.verdict(&forged, &cards, &cards[0]),
            Verdict::VoidRevision,
            "a widened plan that kept the old stamp approves nothing"
        );
    }

    #[test]
    fn a_plan_that_does_not_validate_under_its_own_stamp_approves_nothing() {
        let mut plan = plan(2);
        // A stamp the plan can prove and a graph that cannot run: the digest is not the only thing a
        // reviewer was shown.
        plan.units[1].depends_on = vec!["u-99".to_string()];
        plan.revision = plan.digest();
        let cards = batch(&plan, 2);
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::VoidRevision,
            "an approval written for a plan that never validated is not an approval"
        );
        assert!(ledger.dispatchable(&plan, &cards).is_empty());
    }

    #[test]
    fn a_card_naming_an_ungranted_environment_variable_is_refused() {
        let plan = plan(1);
        let mut cards = batch(&plan, 1);
        cards[0].env_allowlist.push("AWS_ACCESS_KEY_ID".to_string());
        let mut ledger = ledger(&plan);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::EnvNotGranted,
            "the driver was never given that name, so the card asks for something it cannot get"
        );
        assert!(ledger.dispatchable(&plan, &cards).is_empty());
    }

    #[test]
    fn an_answer_can_be_changed_but_never_forgotten() {
        let plan = plan(1);
        let cards = batch(&plan, 1);
        let mut ledger = ledger(&plan);
        ledger.answer("card-00", false);
        assert_eq!(ledger.verdict(&plan, &cards, &cards[0]), Verdict::Denied);
        ledger.answer("card-00", true);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[0]),
            Verdict::ApprovedRevision
        );
        assert!(ledger.is_answered("card-00"));
        assert!(!ledger.is_answered("card-01"));
    }

    #[test]
    fn a_refused_card_stays_refused_after_a_second_nod() {
        let plan = plan(2);
        let cards = batch(&plan, 2);
        let mut ledger = ledger(&plan);
        ledger.answer("card-01", false);
        ledger.approve_plan(&cards);
        assert_eq!(
            ledger.verdict(&plan, &cards, &cards[1]),
            Verdict::Denied,
            "answering a batch twice must not turn the card somebody said no to into a yes"
        );
    }
}
