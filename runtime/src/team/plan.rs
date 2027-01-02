//! How a plan reaches the person who approves it: the same frames law #13 reads, off a file.

use protocol::{HandoffCard, HandoffObject, TeamPlanDag};

/// Decode what `--plan` was pointed at. Every line is a handoff frame or the file is refused, because a plan
/// that half-reads would ask for a nod over work nobody checked.
///
/// `origin` is only what a refusal points at — a path for a person, nothing a consumer parses.
pub fn read_plan(text: &str, origin: &str) -> Result<(TeamPlanDag, Vec<HandoffCard>), String> {
    let mut plan: Option<(String, TeamPlanDag)> = None;
    let mut cards: Vec<HandoffCard> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let where_about = format!("{origin}:{}", index + 1);
        let object = HandoffObject::decode(line)
            .map_err(|why| format!("{where_about} is not a handoff frame: {why}"))?;
        match object {
            HandoffObject::Plan(stated) => {
                if plan.is_some() {
                    return Err(format!(
                        "{where_about} states a second plan for one session"
                    ));
                }
                plan = Some((where_about, stated));
            }
            HandoffObject::Card(card) => {
                card.validate()
                    .map_err(|why| format!("{where_about} card {}: {why}", card.card_id))?;
                cards.push(card);
            }
        }
    }
    let (plan_at, plan) = plan.ok_or_else(|| format!("{origin} carries no team_plan"))?;
    plan.validate()
        .map_err(|why| format!("{plan_at} plan {}: {why}", plan.plan_id))?;
    if cards.is_empty() {
        return Err(format!("{origin} carries no handoff card to approve"));
    }
    Ok((plan, cards))
}

#[cfg(test)]
mod tests {
    use protocol::CostCap;

    use super::*;
    use crate::fixtures::{batch, plan};

    /// The same bytes a `--plan` file would hold: one plan, the cards that hang off it.
    fn file(plan: &TeamPlanDag, cards: &[HandoffCard]) -> String {
        let mut lines = vec![frame(HandoffObject::Plan(plan.clone()))];
        lines.extend(
            cards
                .iter()
                .map(|card| frame(HandoffObject::Card(card.clone()))),
        );
        lines.join("\n") + "\n"
    }

    fn frame(object: HandoffObject) -> String {
        String::from_utf8(object.encode().expect("a handoff object encodes"))
            .expect("frames are utf-8")
            .trim_end()
            .to_string()
    }

    #[test]
    fn a_handoff_file_reads_back_as_the_plan_and_cards_it_states() {
        let dag = plan(2);
        let cards = batch(&dag, 2);
        let text = file(&dag, &cards);
        let (read, read_cards) = read_plan(&text, "plan.ndjson").expect("the file reads");
        assert_eq!(read, dag, "the plan came back changed");
        assert_eq!(read_cards, cards, "the cards came back changed");
    }

    #[test]
    fn a_blank_line_between_frames_is_not_a_frame() {
        let dag = plan(1);
        let cards = batch(&dag, 1);
        let spaced = file(&dag, &cards).replace("\n", "\n \n");
        let (read, read_cards) =
            read_plan(&spaced, "plan.ndjson").expect("a padded file still reads");
        assert_eq!(read, dag, "the blank lines changed the plan");
        assert_eq!(read_cards, cards, "the blank lines changed the cards");
    }

    #[test]
    fn a_card_that_does_not_validate_is_refused_by_the_line_it_sits_on() {
        let dag = plan(1);
        let mut cards = batch(&dag, 1);
        cards[0].cap = CostCap::default();
        let error = read_plan(&file(&dag, &cards), "plan.ndjson")
            .expect_err("a handoff with no ceiling was accepted");
        assert!(error.contains("plan.ndjson:2"), "{error}");
        assert!(error.contains("card-00"), "{error}");
        assert!(error.contains("ceiling"), "{error}");
    }

    #[test]
    fn a_frame_the_wire_refuses_names_the_line_it_failed_on() {
        let dag = plan(1);
        let text = file(&dag, &batch(&dag, 1)).replace(r#""plan_id":"plan-t012""#, r#""plan_id":"#);
        let error = read_plan(&text, "plan.ndjson").expect_err("a cut frame was accepted");
        assert!(error.contains("plan.ndjson:1"), "{error}");
        assert!(error.contains("not a handoff frame"), "{error}");
    }

    #[test]
    fn a_plan_that_cannot_prove_its_own_revision_is_refused_before_the_question() {
        let dag = plan(1);
        let text = file(&dag, &batch(&dag, 1)).replace(
            &format!(r#""revision":"{}""#, dag.revision),
            r#""revision":"sha256:8f3a91c2""#,
        );
        let error =
            read_plan(&text, "plan.ndjson").expect_err("a hand-stamped revision was accepted");
        assert!(error.contains("plan.ndjson:1"), "{error}");
        assert!(error.contains("is not this plan's own digest"), "{error}");
    }

    #[test]
    fn a_file_with_no_plan_or_no_card_or_two_plans_says_which_is_missing() {
        let dag = plan(1);
        let cards = batch(&dag, 1);
        let with_plan = file(&dag, &[]);
        assert!(
            read_plan(&with_plan, "plan.ndjson")
                .expect_err("a plan with nothing to run was accepted")
                .contains("no handoff card"),
            "the refusal did not say what was missing"
        );
        let with_cards = frame(HandoffObject::Card(cards[0].clone()));
        assert!(
            read_plan(&with_cards, "plan.ndjson")
                .expect_err("cards with no plan behind them were accepted")
                .contains("no team_plan"),
            "the refusal did not say what was missing"
        );
        let twice = format!("{with_plan}{with_plan}");
        assert!(
            read_plan(&twice, "plan.ndjson")
                .expect_err("two plans for one session were accepted")
                .contains("a second plan"),
            "the refusal did not say what was wrong"
        );
    }
}
