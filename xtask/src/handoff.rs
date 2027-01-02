//! Law #13: a handoff is a declared wire object, never a paragraph.
//!
//! `protocol::HandoffObject` is what a handoff is made of, and this law keeps the two ways it can
//! rot apart: the cards committed to this repo have to read back through that type and pass its own
//! validation, and a card must not turn up inside text that is fed to a model, where nothing checks
//! it. A handoff that only exists as prose cannot be refused, so it cannot be approved either.

use crate::snapshot::{Snapshot, SourceFile};
use protocol::{HandoffCard, HandoffError, HandoffObject, TeamPlanDag};

/// Where handoff frames are committed. A card that lives nowhere in this tree is a card nobody can
/// read back, which is the failure this law is about.
pub const HANDOFF_TREE: &str = "fixtures/protocol";

/// Closed list of surfaces whose text is handed to a model. The trees arrive with their own rows, so
/// the scan is empty on this tree today and starts biting the moment one of them exists.
pub const PROMPT_SURFACES: &[&str] = &["skills", "mcp"];

/// The two keys that make a payload a handoff card rather than a sentence about one.
const CARD_KEYS: [&str; 2] = ["\"card_id\"", "\"plan_revision\""];

/// Law entry point: the handoff data and the prompt text in the snapshot, nothing else.
pub fn check(snap: &Snapshot) -> Vec<String> {
    let frames = snap
        .tracked
        .iter()
        .filter(|file| is_handoff_fixture(&file.path))
        .cloned()
        .collect::<Vec<SourceFile>>();
    let prompts = snap
        .tracked
        .iter()
        .filter(|file| is_prompt_surface(&file.path))
        .cloned()
        .collect::<Vec<SourceFile>>();
    findings(&frames, &prompts)
}

fn is_handoff_fixture(path: &str) -> bool {
    path.starts_with(HANDOFF_TREE) && (path.ends_with(".ndjson") || path.ends_with(".json"))
}

fn is_prompt_surface(path: &str) -> bool {
    PROMPT_SURFACES
        .iter()
        .any(|surface| path == *surface || path.starts_with(&format!("{surface}/")))
}

/// What the committed handoff data disagrees with its own type about.
pub fn findings(frames: &[SourceFile], prompts: &[SourceFile]) -> Vec<String> {
    let mut found = Vec::new();
    let mut plans: Vec<TeamPlanDag> = Vec::new();
    let mut cards: Vec<(String, HandoffCard)> = Vec::new();

    for file in frames {
        for (index, line) in file.content.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let loc = format!("{}:{}", file.path, index + 1);
            match HandoffObject::decode(line) {
                Ok(HandoffObject::Card(card)) => {
                    if let Err(why) = card.validate() {
                        found.push(format!("{loc} card {}: {why}", card.card_id));
                    }
                    cards.push((loc, card));
                }
                Ok(HandoffObject::Plan(plan)) => {
                    if let Err(why) = plan.validate() {
                        found.push(format!("{loc} plan {}: {why}", plan.plan_id));
                    }
                    plans.push(plan);
                }
                Err(why) => {
                    if names_a_handoff(line) {
                        found.push(format!("{loc} is a handoff frame the wire refuses: {why}"));
                    }
                }
            }
        }
    }

    for (loc, card) in &cards {
        if plans.is_empty() {
            found.push(format!(
                "{loc} card {}: cites revision {} but no committed plan states it",
                card.card_id, card.plan_revision
            ));
            continue;
        }
        let refused: Vec<HandoffError> = plans
            .iter()
            .filter_map(|plan| plan.covers(card).err())
            .collect();
        if refused.len() == plans.len() {
            found.push(format!("{loc} card {}: {}", card.card_id, refused[0]));
        }
    }

    for file in prompts {
        if CARD_KEYS.iter().all(|key| file.content.contains(key)) {
            found.push(format!(
                "{} carries a handoff card as prompt text instead of a wire frame",
                file.path
            ));
        }
    }

    found
}

/// A line too broken to parse can still say what it wanted to be, and that is what this law reads.
fn names_a_handoff(line: &str) -> bool {
    line.contains("\"handoff_card\"") || line.contains("\"team_plan\"")
}

/// One handoff frame, exactly as it would sit in a fixture file.
fn frame(content: &str) -> SourceFile {
    SourceFile {
        path: "fixtures/protocol/probe.ndjson".to_string(),
        content: format!("{content}\n"),
    }
}

/// The revision `plan(REV)` proves about itself, by `TeamPlanDag::digest()` over its own bytes. A probe
/// carrying any other stamp trips the derivation rule instead of the rule it plants, so
/// `the_probe_plan_states_the_revision_it_proves` pins this to the type.
const REV: &str = "sha256:7f03fd1023fad7b17b3d2e2472d5217d8d2b9ddf314174adce675a7180382ced";

/// A revision no committed plan states.
const REV_UNSTATED: &str =
    "sha256:0000000000000000000000000000000000000000000000000000000000000000";

fn plan(revision: &str) -> String {
    format!(
        r#"{{"v":1,"type":"team_plan","plan_id":"probe-plan","revision":"{revision}","units":[{{"unit_id":"u1","objective":"sửa ci.yml","depends_on":[],"scope":{{"write":[".github/workflows/ci.yml"],"read":[]}}}}]}}"#
    )
}

fn card(plan_revision: &str) -> String {
    format!(
        r#"{{"v":1,"type":"handoff_card","card_id":"probe-card","unit_id":"u1","plan_revision":"{plan_revision}","backend":"opencode","lane":"external","jail":"non-enforced","egress":"provider-managed","scope":{{"write":[".github/workflows/ci.yml"],"read":[]}},"lease":{{"mode":"single_writer","paths":[".github/workflows/ci.yml"]}},"env_allowlist":["HOME"],"cap":{{"seconds":600,"tokens":null,"credits":null}}}}"#
    )
}

fn plan_and_card(plan: &str, card: &str) -> Vec<SourceFile> {
    vec![frame(&format!("{plan}\n{card}"))]
}

pub fn plant_unparsable_card(snap: &mut Snapshot) {
    snap.tracked
        .push(frame(r#"{"v":1,"type":"handoff_card","card_id":"cut-off"#));
}

pub fn plant_missing_non_enforced_flag(snap: &mut Snapshot) {
    let widened = card(REV).replace(r#""jail":"non-enforced""#, r#""jail":"enforced""#);
    snap.tracked
        .append(&mut plan_and_card(&plan(REV), &widened));
}

pub fn plant_write_without_lease(snap: &mut Snapshot) {
    let unleased = card(REV).replace(r#""mode":"single_writer""#, r#""mode":"read_only""#);
    snap.tracked
        .append(&mut plan_and_card(&plan(REV), &unleased));
}

pub fn plant_card_as_prompt_text(snap: &mut Snapshot) {
    snap.tracked.push(SourceFile {
        path: "skills/felinum/SKILL.md".to_string(),
        content: format!(
            "Pass the work on like this:\n\n```json\n{}\n```\n",
            card(REV)
        ),
    });
}

pub fn plant_card_outside_its_plan(snap: &mut Snapshot) {
    snap.tracked
        .append(&mut plan_and_card(&plan(REV), &card(REV_UNSTATED)));
}

pub fn plant_card_without_a_plan(snap: &mut Snapshot) {
    snap.tracked.push(frame(&card(REV)));
}

/// The plan a reviewer approved, with one objective reworded after the fact and the old stamp left on
/// it. This is what a plan-level approval has to survive: nothing may read a nod against new bytes.
pub fn plant_plan_reworded_under_its_revision(snap: &mut Snapshot) {
    let reworded = plan(REV).replace("sửa ci.yml", "sửa ci.yml và sửa gate");
    snap.tracked
        .append(&mut plan_and_card(&reworded, &card(REV)));
}

pub const REDS: &[crate::laws::RedCase] = &[
    crate::laws::RedCase {
        name: "handoff frame that does not read back as a card",
        plant: plant_unparsable_card,
    },
    crate::laws::RedCase {
        name: "external card without the non-enforced flags",
        plant: plant_missing_non_enforced_flag,
    },
    crate::laws::RedCase {
        name: "write scope carried on a read-only lease",
        plant: plant_write_without_lease,
    },
    crate::laws::RedCase {
        name: "card quoted inside prompt text",
        plant: plant_card_as_prompt_text,
    },
    crate::laws::RedCase {
        name: "card citing a revision its committed plan does not carry",
        plant: plant_card_outside_its_plan,
    },
    crate::laws::RedCase {
        name: "card with no committed plan behind it",
        plant: plant_card_without_a_plan,
    },
    crate::laws::RedCase {
        name: "plan reworded under the revision it still states",
        plant: plant_plan_reworded_under_its_revision,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Snapshot;
    use protocol::HandoffObject;

    #[test]
    fn the_probe_plan_states_the_revision_it_proves() {
        let Ok(HandoffObject::Plan(parsed)) = HandoffObject::decode(&plan(REV)) else {
            panic!("the probe plan has to read back as a plan: {REV}");
        };
        assert_eq!(parsed.revision, parsed.digest());
        assert_eq!(parsed.validate(), Ok(()));
    }

    #[test]
    fn a_snapshot_without_handoff_data_has_nothing_to_find() {
        assert_eq!(findings(&[], &[]), Vec::<String>::new());
        assert_eq!(check(&Snapshot::probe()), Vec::<String>::new());
    }

    #[test]
    fn an_unparsable_handoff_frame_is_a_finding() {
        let mut snap = Snapshot::probe();
        plant_unparsable_card(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("the wire refuses"), "{report:?}");
    }

    #[test]
    fn a_card_declared_in_prompt_text_is_a_finding() {
        let mut snap = Snapshot::probe();
        plant_card_as_prompt_text(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("prompt text"), "{report:?}");
        assert!(report[0].contains("skills/felinum"), "{report:?}");
    }

    #[test]
    fn an_external_card_that_claims_an_enforced_jail_is_refused() {
        let mut snap = Snapshot::probe();
        plant_missing_non_enforced_flag(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("jail `enforced`"), "{report:?}");
        assert!(report[0].contains("probe-card"), "{report:?}");
    }

    #[test]
    fn a_write_scope_on_a_read_only_lease_is_refused() {
        let mut snap = Snapshot::probe();
        plant_write_without_lease(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("read-only lease"), "{report:?}");
    }

    #[test]
    fn a_card_outside_its_plan_revision_is_a_finding() {
        let mut snap = Snapshot::probe();
        plant_card_outside_its_plan(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(
            report[0].contains(&format!("approved under {REV_UNSTATED}")),
            "{report:?}"
        );
    }

    #[test]
    fn a_plan_reworded_under_its_own_revision_is_a_finding() {
        let mut snap = Snapshot::probe();
        plant_plan_reworded_under_its_revision(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(
            report[0].contains("is not this plan's own digest"),
            "{report:?}"
        );
        assert!(report[0].contains("plan probe-plan"), "{report:?}");
    }

    #[test]
    fn a_card_with_no_committed_plan_is_a_finding() {
        let mut snap = Snapshot::probe();
        plant_card_without_a_plan(&mut snap);
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("no committed plan"), "{report:?}");
    }

    #[test]
    fn a_card_and_plan_that_agree_report_nothing() {
        let mut snap = Snapshot::probe();
        snap.tracked
            .append(&mut plan_and_card(&plan(REV), &card(REV)));
        assert_eq!(check(&snap), Vec::<String>::new());
    }

    #[test]
    fn a_frame_that_is_not_a_handoff_leaves_the_law_alone() {
        let mut snap = Snapshot::probe();
        snap.tracked
            .push(frame(r#"{"v":1,"type":"turn_started","turn_id":"t-1"}"#));
        assert_eq!(check(&snap), Vec::<String>::new());
    }

    #[test]
    fn a_frame_on_a_wrong_schema_version_is_refused() {
        let mut snap = Snapshot::probe();
        snap.tracked
            .push(frame(&card(REV).replace(r#""v":1,"#, r#""v":2,"#)));
        let report = check(&snap);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("schema 2"), "{report:?}");
    }

    #[test]
    fn the_committed_handoff_fixture_reads_back_through_the_wire_type() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let text = std::fs::read_to_string(root.join(HANDOFF_TREE).join("handoff.ndjson"))
            .expect("fixtures/protocol/handoff.ndjson is the data law #13 checks");
        let file = SourceFile {
            path: format!("{HANDOFF_TREE}/handoff.ndjson"),
            content: text,
        };
        let found = findings(std::slice::from_ref(&file), &[]);
        assert!(
            found.is_empty(),
            "committed handoff data is refused: {found:?}"
        );
    }
}
