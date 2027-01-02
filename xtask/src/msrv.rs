//! Law #10: a declared floor is only real if the graph the single root lockfile resolved can be
//! built at it. Every edge counts, dev and build included, because the same lock pins all of them.

use crate::laws::{MSRV_CRATES, RedCase};
use crate::snapshot::{CrateNode, Snapshot};

pub fn check(snap: &Snapshot) -> Vec<String> {
    if snap.graph.is_empty() {
        return vec![
            "cargo metadata resolved no packages, so no floor has a graph to be measured against"
                .to_string(),
        ];
    }
    let mut found = Vec::new();
    let mut held: Vec<&str> = Vec::new();
    let mut graded: Vec<&CrateNode> = Vec::new();
    for member in snap.graph.iter().filter(|node| node.member) {
        held.push(member.name.as_str());
        if MSRV_CRATES.contains(&member.name.as_str()) {
            graded.push(member);
        } else {
            found.push(format!(
                "{} is a workspace member outside MSRV_CRATES, so no floor is measured for it",
                member.name
            ));
        }
    }
    for name in MSRV_CRATES {
        if !held.contains(name) {
            found.push(format!(
                "MSRV_CRATES grades {name}, but no workspace member carries that name"
            ));
        }
    }
    graded.sort_by(|left, right| left.name.cmp(&right.name));
    for member in graded {
        if let Some(dir) = member.manifest_dir.as_deref().filter(|dir| !dir.is_empty())
            && snap
                .repo_files
                .iter()
                .any(|path| path == &format!("{dir}/Cargo.lock"))
        {
            found.push(format!(
                "{dir}/Cargo.lock exists, but the workspace resolves through one root Cargo.lock"
            ));
        }
        let Some(declared) = member.rust_version.as_deref() else {
            found.push(format!(
                "{} declares no rust-version, so law #10 has no floor to measure",
                member.name
            ));
            continue;
        };
        let Some((demand, key)) = top_demand(snap, member) else {
            continue;
        };
        if key > floor_key(declared) {
            let floor = demand.rust_version.as_deref().unwrap_or_default();
            found.push(format!(
                "{} declares rust-version {declared}, but {} {} in its graph demands {floor}",
                member.name, demand.name, demand.version
            ));
        }
    }
    found
}

/// The package a member's graph pushes hardest against, so a finding names the thing to fix rather
/// than the whole closure.
fn top_demand<'s>(
    snap: &'s Snapshot,
    from: &CrateNode,
) -> Option<(&'s CrateNode, (u32, u32, u32))> {
    let mut seen = vec![from.id.clone()];
    let mut queue = from.deps.clone();
    let mut best: Option<(&'s CrateNode, (u32, u32, u32))> = None;
    while let Some(id) = queue.pop() {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let Some(node) = snap.graph.iter().find(|candidate| candidate.id == id) else {
            continue;
        };
        if let Some(floor) = node.rust_version.as_deref() {
            let key = floor_key(floor);
            let takes_over = best.is_none_or(|(other, other_key)| {
                key > other_key || (key == other_key && node.name < other.name)
            });
            if takes_over {
                best = Some((node, key));
            }
        }
        queue.extend(node.deps.iter().cloned());
    }
    best
}

fn floor_key(floor: &str) -> (u32, u32, u32) {
    let mut parts = floor
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or_default());
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    )
}

/// A member name no directory of this repo may ever hold, so the plant that reports an ungraded
/// member keeps reporting one however the closed list grows.
const PHANTOM_MEMBER: &str = "phantom";

pub const REDS: &[RedCase] = &[
    RedCase {
        name: "member lockfile beside its manifest",
        plant: plant_member_lockfile,
    },
    RedCase {
        name: "floor below the graph it resolved",
        plant: plant_floor_below_graph,
    },
    RedCase {
        name: "path dependency floor above the crate pointing at it",
        plant: plant_child_above_parent,
    },
    RedCase {
        name: "demand reached through a transitive edge",
        plant: plant_transitive_demand,
    },
    RedCase {
        name: "member without a declared floor",
        plant: plant_missing_floor,
    },
    RedCase {
        name: "member outside the closed list",
        plant: plant_ungraded_member,
    },
    RedCase {
        name: "closed list naming a crate the workspace no longer holds",
        plant: plant_stale_name,
    },
    RedCase {
        name: "resolved graph with no packages",
        plant: plant_empty_graph,
    },
];

fn node(
    id: &str,
    name: &str,
    version: &str,
    member: bool,
    dir: Option<&str>,
    floor: &str,
) -> CrateNode {
    CrateNode {
        id: id.to_string(),
        name: name.to_string(),
        version: version.to_string(),
        member,
        manifest_dir: dir.map(str::to_string),
        rust_version: (!floor.is_empty()).then(|| floor.to_string()),
        deps: Vec::new(),
    }
}

fn set_floor(snap: &mut Snapshot, name: &str, floor: &str) {
    if let Some(target) = snap.graph.iter_mut().find(|n| n.name == name) {
        target.rust_version = (!floor.is_empty()).then(|| floor.to_string());
    }
}

fn plant_member_lockfile(snap: &mut Snapshot) {
    snap.repo_files.push("protocol/Cargo.lock".to_string());
}

fn plant_empty_graph(snap: &mut Snapshot) {
    snap.graph.clear();
}

fn plant_floor_below_graph(snap: &mut Snapshot) {
    set_floor(snap, "protocol", "1.83");
}

fn plant_child_above_parent(snap: &mut Snapshot) {
    set_floor(snap, "protocol", "1.90");
}

fn plant_missing_floor(snap: &mut Snapshot) {
    set_floor(snap, "protocol", "");
}

fn plant_ungraded_member(snap: &mut Snapshot) {
    let mut extra = node(
        "path+phantom#0.1.0",
        PHANTOM_MEMBER,
        "0.1.0",
        true,
        Some(PHANTOM_MEMBER),
        "1.88",
    );
    extra.deps.push("path+protocol#0.1.0".to_string());
    snap.graph.push(extra);
}

fn plant_stale_name(snap: &mut Snapshot) {
    snap.graph.retain(|n| n.name != "protocol");
}

fn plant_transitive_demand(snap: &mut Snapshot) {
    snap.graph.push(node(
        "registry+halfbrown#0.9.0",
        "halfbrown",
        "0.9.0",
        false,
        None,
        "1.95",
    ));
    if let Some(target) = snap.graph.iter_mut().find(|n| n.name == "indexmap") {
        target.deps.push("registry+halfbrown#0.9.0".to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Snapshot;

    #[test]
    fn a_clean_snapshot_reports_nothing() {
        assert_eq!(check(&Snapshot::probe()), Vec::<String>::new());
    }

    #[test]
    fn a_second_lockfile_beside_a_member_splits_the_graph() {
        let mut snap = Snapshot::probe();
        plant_member_lockfile(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "protocol/Cargo.lock exists, but the workspace resolves through one root Cargo.lock"
            ]
        );
    }

    #[test]
    fn a_floor_below_the_graph_it_resolved_is_red() {
        let mut snap = Snapshot::probe();
        plant_floor_below_graph(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "protocol declares rust-version 1.83, but indexmap 2.15.0 in its graph demands 1.85"
            ]
        );
    }

    #[test]
    fn a_path_dependency_floor_above_its_parent_is_red() {
        let mut snap = Snapshot::probe();
        plant_child_above_parent(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "runtime declares rust-version 1.88, but protocol 0.1.0 in its graph demands 1.90",
                "xtask declares rust-version 1.88, but protocol 0.1.0 in its graph demands 1.90"
            ]
        );
    }

    #[test]
    fn a_demand_reaches_the_crate_that_declared_it_transitively() {
        let mut snap = Snapshot::probe();
        plant_transitive_demand(&mut snap);
        let found = check(&snap);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(
            found[0].contains("halfbrown 0.9.0") && found[0].starts_with("protocol"),
            "{found:?}"
        );
    }

    #[test]
    fn a_member_without_a_declared_floor_is_red() {
        let mut snap = Snapshot::probe();
        plant_missing_floor(&mut snap);
        assert_eq!(
            check(&snap),
            vec!["protocol declares no rust-version, so law #10 has no floor to measure"]
        );
    }

    #[test]
    fn a_member_the_closed_list_does_not_grade_is_red() {
        let mut snap = Snapshot::probe();
        plant_ungraded_member(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "phantom is a workspace member outside MSRV_CRATES, so no floor is measured for it"
            ]
        );
    }

    #[test]
    fn the_ungraded_member_plant_stays_outside_the_list_it_proves_against() {
        assert!(
            !MSRV_CRATES.contains(&PHANTOM_MEMBER),
            "{PHANTOM_MEMBER} joined the closed list, so the plant reports nothing and the red case is inert"
        );
        assert!(
            !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../phantom")
                .exists(),
            "a crate named {PHANTOM_MEMBER} now exists, so the plant duplicates real state"
        );
    }

    #[test]
    fn a_stale_name_in_the_closed_list_is_red() {
        let mut snap = Snapshot::probe();
        plant_stale_name(&mut snap);
        assert_eq!(
            check(&snap),
            vec!["MSRV_CRATES grades protocol, but no workspace member carries that name"]
        );
    }

    #[test]
    fn an_unresolved_graph_reports_instead_of_passing() {
        let mut snap = Snapshot::probe();
        plant_empty_graph(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "cargo metadata resolved no packages, so no floor has a graph to be measured against"
            ]
        );
    }

    #[test]
    fn the_closed_list_matches_the_workspace_members_on_disk() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
        let text = std::fs::read_to_string(&root).expect("the root manifest must be readable");
        let declared = members_of(&text);
        assert!(!declared.is_empty());
        for name in &declared {
            assert!(
                MSRV_CRATES.contains(&name.as_str()),
                "{name} is a workspace member missing from MSRV_CRATES"
            );
        }
        for name in MSRV_CRATES {
            assert!(
                declared.iter().any(|held| held == name),
                "MSRV_CRATES grades {name}, which the workspace no longer holds"
            );
        }
    }

    fn members_of(root_manifest: &str) -> Vec<String> {
        let line = root_manifest
            .lines()
            .find(|line| line.trim_start().starts_with("members"))
            .unwrap_or_default();
        let list = line.split('[').nth(1).unwrap_or_default();
        let list = list.split(']').next().unwrap_or(list);
        list.split(',')
            .map(|entry| entry.trim().trim_matches('"').to_string())
            .filter(|entry| !entry.is_empty())
            .collect()
    }
}
