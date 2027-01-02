//! One set of handoff shapes for the tests that need a decided plan.
//!
//! The ledger and the terminal read the same object, so they are given the same one here: a plan whose stamp
//! its own bytes prove, and cards that sit inside it unless a test says otherwise.

use protocol::{
    CostCap, Egress, HandoffCard, Jail, Lane, Lease, LeaseMode, PlanUnit, Scope, TeamPlanDag,
};

/// The environment names a session in these tests is granted.
pub const GRANTED: &[&str] = &["PATH", "HOME", "XDG_CACHE_HOME"];

pub fn scope(write: &[&str], read: &[&str]) -> Scope {
    Scope {
        write: write.iter().map(|path| (*path).to_string()).collect(),
        read: read.iter().map(|path| (*path).to_string()).collect(),
    }
}

/// A plan of `units` linear units: `u-00` has no premise and every later one waits on the unit before it, so
/// a refusal anywhere upstream is visible downstream.
pub fn plan(units: usize) -> TeamPlanDag {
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
pub fn card(card_id: &str, unit_id: &str, plan: &TeamPlanDag) -> HandoffCard {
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

pub fn batch(plan: &TeamPlanDag, units: usize) -> Vec<HandoffCard> {
    (0..units)
        .map(|index| card(&format!("card-{index:02}"), &format!("u-{index:02}"), plan))
        .collect()
}
