//! Machine laws of this repository (#1-#14). Only laws whose behaviour exists are enforceable;
//! the rest arrive with their registry rows.

use crate::handoff;
use crate::licences;
use crate::msrv;
use crate::palette;
use crate::platform;
use crate::registry;
use crate::snapshot::{Dependency, Snapshot};

/// Closed scan set: every Rust source tree this repo may hold. A new crate changes this constant in
/// the same commit that lands the crate.
pub const SCAN_TREES: &[&str] = &[
    "protocol/src",
    "tool-runtime/src",
    "provider-plane/src",
    "runtime/src",
    "supervisor/src",
    "process-tree/src",
    "xtask/src",
    "desktop/src-tauri/src",
    "fuzz/src",
];

/// Trees exempt from the panic ratchet. Empty means nothing is exempt.
pub const PANIC_TREES: &[&str] = &[];

/// Closed floor list: every workspace member whose `rust-version` law #10 measures. A crate joining
/// `[workspace] members` joins this list in the same commit that lands it.
pub const MSRV_CRATES: &[&str] = &["process-tree", "protocol", "runtime", "supervisor", "xtask"];

/// A row is one tolerated `.unwrap()` outside `#[cfg(test)]`. Opened at its full size; it may only shrink.
pub const PANIC_DEBT: &[(&str, usize)] = &[];

pub type Check = fn(&Snapshot) -> Vec<String>;
pub type Plant = fn(&mut Snapshot);

pub struct RedCase {
    pub name: &'static str,
    pub plant: Plant,
}

pub struct Law {
    pub name: &'static str,
    pub owner_row: &'static str,
    pub check: Check,
    pub reds: &'static [RedCase],
}

pub const LAWS: &[Law] = &[
    Law {
        name: "law #4 python-free",
        owner_row: "T002",
        check: python_free,
        reds: &[RedCase {
            name: "python file present",
            plant: plant_python,
        }],
    },
    Law {
        name: "law #5 registry shape",
        owner_row: "T002",
        check: registry_shape,
        reds: &[
            RedCase {
                name: "status outside the set",
                plant: plant_bad_status,
            },
            RedCase {
                name: "column misalignment",
                plant: plant_misaligned,
            },
            RedCase {
                name: "done row without a pr reference",
                plant: plant_done_without_pr,
            },
            RedCase {
                name: "duplicate id",
                plant: plant_duplicate_id,
            },
        ],
    },
    Law {
        name: "law #8 panic ratchet",
        owner_row: "T002",
        check: panic_ratchet,
        reds: &[
            RedCase {
                name: "unwrap outside cfg(test)",
                plant: plant_unwrap,
            },
            RedCase {
                name: "unwrap in a scanned tree inside a comment-free statement",
                plant: plant_unwrap_deep,
            },
        ],
    },
    Law {
        name: "law #14 dependency licences",
        owner_row: "T002",
        check: dependency_licences,
        reds: &[
            RedCase {
                name: "copyleft licence",
                plant: plant_copyleft,
            },
            RedCase {
                name: "missing licence",
                plant: plant_missing_licence,
            },
        ],
    },
    Law {
        name: "law #13 handoff is wire data",
        owner_row: "T007",
        check: handoff::check,
        reds: handoff::REDS,
    },
    Law {
        name: "law #12 palette pin",
        owner_row: "T006",
        check: palette::check,
        reds: &[
            RedCase {
                name: "token declared without a pin entry",
                plant: palette::plant_unpinned_token,
            },
            RedCase {
                name: "pinned token re-tinted in the stylesheet",
                plant: palette::plant_retinted_token,
            },
            RedCase {
                name: "pinned token no longer declared",
                plant: palette::plant_dropped_token,
            },
        ],
    },
    Law {
        name: "law #1 platform adapters",
        owner_row: "T010",
        check: platform::check,
        reds: platform::REDS,
    },
    Law {
        name: "law #10 manifest floors",
        owner_row: "T008",
        check: msrv::check,
        reds: msrv::REDS,
    },
];

fn python_free(snap: &Snapshot) -> Vec<String> {
    snap.repo_files
        .iter()
        .filter(|path| path.ends_with(".py"))
        .map(|path| format!("python file: {path}"))
        .collect()
}

fn plant_python(snap: &mut Snapshot) {
    snap.repo_files.push("probe/gate_probe.py".to_string());
}

fn registry_shape(snap: &Snapshot) -> Vec<String> {
    match &snap.registry_text {
        None => vec![format!("{} is missing", crate::snapshot::REGISTRY_PATH)],
        Some(text) => registry::violations(text),
    }
}

fn probe_registry(rows: &str) -> String {
    let header = "| ID | Task | Status | Notes/PR |\n|---|---|---|---|\n";
    format!("{header}{rows}")
}

fn plant_bad_status(snap: &mut Snapshot) {
    snap.registry_text = Some(probe_registry("| T002 | gate | IN PROGRESS |  |\n"));
}

fn plant_misaligned(snap: &mut Snapshot) {
    snap.registry_text = Some(probe_registry("| T002 | gate | DONE\n"));
}

fn plant_done_without_pr(snap: &mut Snapshot) {
    snap.registry_text = Some(probe_registry("| T002 | gate | DONE |  |\n"));
}

fn plant_duplicate_id(snap: &mut Snapshot) {
    snap.registry_text = Some(probe_registry(
        "| T002 | gate | DONE | PR #2 |\n| T002 | gate again | TODO |  |\n",
    ));
}

fn panic_ratchet(snap: &Snapshot) -> Vec<String> {
    panic_ratchet_against(snap, PANIC_DEBT)
}

fn panic_ratchet_against(snap: &Snapshot, debt: &[(&str, usize)]) -> Vec<String> {
    let mut findings = Vec::new();
    for source in &snap.sources {
        if !scanned_tree(&source.path) {
            continue;
        }
        let found = unwrap_sites(&source.content);
        let allowed = debt
            .iter()
            .find(|(path, _)| *path == source.path)
            .map_or(0, |(_, count)| *count);
        if found > allowed {
            findings.push(format!(
                "{}: {found} .unwrap() outside #[cfg(test)], PANIC_DEBT allows {allowed}",
                source.path
            ));
        } else if found < allowed {
            findings.push(format!(
                "{}: PANIC_DEBT allows {allowed} but only {found} remain; lower the row in the same commit",
                source.path
            ));
        }
    }
    findings
}

pub fn scanned_tree(path: &str) -> bool {
    SCAN_TREES
        .iter()
        .filter(|tree| !PANIC_TREES.contains(tree))
        .any(|tree| path.starts_with(&format!("{tree}/")))
}

/// A test target sits beside `src/`, so the harness runs tests the platform scan never looks at. The
/// test count reads these too; the closed set above stays about source, not about what compiles.
pub fn counted_tree(path: &str) -> bool {
    SCAN_TREES.iter().any(|tree| {
        let mut parts = tree.split('/');
        parts.next().is_some_and(|crate_dir| {
            parts.next().is_some() && path.starts_with(&format!("{crate_dir}/tests/"))
        })
    })
}

fn plant_unwrap(snap: &mut Snapshot) {
    snap.sources.push(crate::snapshot::SourceFile {
        path: "xtask/src/probe.rs".to_string(),
        content: "fn pick(values: &[u8]) -> u8 {\n    values.first().copied().unwrap()\n}\n"
            .to_string(),
    });
}

fn plant_unwrap_deep(snap: &mut Snapshot) {
    snap.sources.push(crate::snapshot::SourceFile {
        path: "xtask/src/deep_probe.rs".to_string(),
        content: concat!(
            "fn load(path: &str) -> String {\n",
            "    // a note mentioning .unwrap() must not count\n",
            "    let text = \"literal .unwrap() inside a string\";\n",
            "    std::fs::read_to_string(path).unwrap();\n",
            "    text.to_string()\n",
            "}\n\n",
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    #[test]\n",
            "    fn unwraps_inside_tests_are_free() {\n",
            "        let value = Some(1).unwrap();\n",
            "        assert_eq!(value, 1);\n",
            "    }\n",
            "}\n",
        )
        .to_string(),
    });
}

fn dependency_licences(snap: &Snapshot) -> Vec<String> {
    snap.dependencies
        .iter()
        .filter(|dep| !licences::evaluate(&dep.licence))
        .map(|dep| {
            if dep.licence.trim().is_empty() {
                format!("{} {} declares no licence", dep.name, dep.version)
            } else {
                format!(
                    "{} {} licence `{}` is outside the allowlist",
                    dep.name, dep.version, dep.licence
                )
            }
        })
        .collect()
}

fn plant_copyleft(snap: &mut Snapshot) {
    snap.dependencies.push(Dependency {
        name: "probe-copyleft".to_string(),
        version: "0.1.0".to_string(),
        licence: "GPL-3.0-only".to_string(),
    });
}

fn plant_missing_licence(snap: &mut Snapshot) {
    snap.dependencies.push(Dependency {
        name: "probe-unlicensed".to_string(),
        version: "0.1.0".to_string(),
        licence: String::new(),
    });
}

/// A check is enforceable only once its owner row reads DONE in the registry; before that the gate
/// prints the skip reason that names the row, never a PASS.
pub fn row_status(owner_row: &str, snap: &Snapshot) -> String {
    let enforceable = snap
        .registry_text
        .as_deref()
        .is_some_and(|text| registry::status_of(text, owner_row).as_deref() == Some("DONE"));
    if enforceable {
        "OK".to_string()
    } else {
        format!("{owner_row} chưa DONE")
    }
}

pub fn count_tests_in(sources: &[crate::snapshot::SourceFile]) -> usize {
    sources
        .iter()
        .map(|source| scan_source(&source.content).tests)
        .sum()
}

/// Counts `.unwrap(` calls that the compiler would compile into a panic path. Sites inside
/// `#[cfg(test)]` regions, comments and literals are skipped; attribute-to-brace pairing is a
/// deliberate heuristic, and a missed site only ever makes the ratchet stricter on new code.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SourceStats {
    pub unwraps: usize,
    pub tests: usize,
}

pub fn unwrap_sites(content: &str) -> usize {
    scan_source(content).unwraps
}

/// One pass over a source file: how many `.unwrap()` calls compile into a panic path, and how many
/// `#[test]` attributes the compiler would register.
pub fn scan_source(content: &str) -> SourceStats {
    let chars: Vec<char> = content.chars().collect();
    let mut stats = SourceStats::default();
    let mut index = 0usize;
    let mut depth = 0usize;
    let mut test_depth: Option<usize> = None;
    let mut pending_attr = false;

    while index < chars.len() {
        let ch = chars[index];

        if ch == '/' && chars.get(index + 1) == Some(&'/') {
            while chars.get(index) != Some(&'\n') {
                index += 1;
                if index >= chars.len() {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && chars.get(index + 1) == Some(&'*') {
            index += 2;
            let mut nesting = 1usize;
            while index < chars.len() && nesting > 0 {
                if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
                    nesting += 1;
                    index += 2;
                } else if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                    nesting -= 1;
                    index += 2;
                } else {
                    index += 1;
                }
            }
            continue;
        }
        if ch == 'r'
            && !index
                .checked_sub(1)
                .is_some_and(|before| chars[before].is_alphanumeric() || chars[before] == '_')
            && let Some(end) = raw_string_end(&chars, index)
        {
            index = end;
            continue;
        }
        if ch == '"' {
            index += 1;
            while index < chars.len() {
                match chars[index] {
                    '\\' => index += 2,
                    '"' => {
                        index += 1;
                        break;
                    }
                    _ => index += 1,
                }
            }
            continue;
        }
        if ch == '#' {
            if matches_at(&chars, index, "#![cfg(test)]") {
                test_depth = Some(0);
            } else if matches_at(&chars, index, "#[cfg(test)]") {
                pending_attr = true;
            } else if matches_at(&chars, index, "#[test]") {
                stats.tests += 1;
                index += "#[test]".len();
                continue;
            }
            index += 1;
            continue;
        }
        if ch == '{' {
            depth += 1;
            if pending_attr {
                test_depth = Some(depth);
                pending_attr = false;
            }
            index += 1;
            continue;
        }
        if ch == '}' {
            if test_depth == Some(depth) {
                test_depth = None;
            }
            depth = depth.saturating_sub(1);
            index += 1;
            continue;
        }
        if starts_with(&chars, index, ".unwrap(") {
            if test_depth.is_none() {
                stats.unwraps += 1;
            }
            index += ".unwrap(".len();
            continue;
        }
        index += 1;
    }

    stats
}

/// The index just past a raw string literal. Fixture JSON in this repo is written raw, and the plain
/// quote scan would pair those quotes at random — hiding the tests that follow the literal or reading
/// its text as attributes.
fn raw_string_end(chars: &[char], at: usize) -> Option<usize> {
    let mut index = at + 1;
    let mut hashes = 0usize;
    while chars.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }
    if chars.get(index) != Some(&'"') {
        return None;
    }
    index += 1;
    while index < chars.len() {
        if chars[index] == '"' {
            let mut hashes_at_end = 0usize;
            while chars.get(index + 1 + hashes_at_end) == Some(&'#') {
                hashes_at_end += 1;
            }
            if hashes_at_end >= hashes {
                return Some(index + 1 + hashes);
            }
        }
        index += 1;
    }
    Some(chars.len())
}

fn starts_with(chars: &[char], at: usize, needle: &str) -> bool {
    chars.len() >= at + needle.chars().count()
        && chars[at..]
            .iter()
            .take(needle.chars().count())
            .copied()
            .eq(needle.chars())
}

fn matches_at(chars: &[char], at: usize, needle: &str) -> bool {
    starts_with(chars, at, needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::SourceFile;

    #[test]
    fn every_law_fails_on_its_own_planted_error() {
        for law in LAWS {
            for case in law.reds {
                let mut snap = Snapshot::probe();
                (case.plant)(&mut snap);
                let findings = (law.check)(&snap);
                assert!(
                    !findings.is_empty(),
                    "{} planted error `{}` produced no finding",
                    law.name,
                    case.name
                );
            }
        }
    }

    #[test]
    fn clean_probe_snapshot_passes_every_law() {
        let snap = Snapshot::probe();
        for law in LAWS {
            assert!(
                (law.check)(&snap).is_empty(),
                "{} reported findings on a clean snapshot",
                law.name
            );
        }
    }

    #[test]
    fn registry_findings_survive_a_real_registry() {
        let text = include_str!("../../docs/TASKS.md");
        let snap = Snapshot {
            registry_text: Some(text.to_string()),
            ..Snapshot::probe()
        };
        assert!(registry_shape(&snap).is_empty());
    }

    #[test]
    fn debt_row_goes_stale_when_an_unwrap_is_removed() {
        let snap = Snapshot {
            sources: vec![SourceFile {
                path: "xtask/src/main.rs".to_string(),
                content: "fn main() {}\n".to_string(),
            }],
            ..Snapshot::probe()
        };
        let findings = panic_ratchet_against(&snap, &[("xtask/src/main.rs", 2)]);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].contains("lower the row"));
    }

    #[test]
    fn unwrap_sites_ignores_comments_strings_and_tests() {
        let clean = unwrap_sites(concat!(
            "// mentions .unwrap() in prose\n",
            "/* block .unwrap() */\n",
            "fn load() -> String {\n",
            "    \"literal .unwrap()\".to_string()\n",
            "}\n",
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    #[test]\n",
            "    fn t() {\n",
            "        assert!(Some(1).unwrap() == 1);\n",
            "    }\n",
            "}\n",
        ));
        assert_eq!(clean, 0);

        let dirty = unwrap_sites(concat!(
            "fn load(text: &str) {\n",
            "    let value = Some(text).unwrap();\n",
            "    let other = Ok(1).unwrap();\n",
            "}\n",
        ));
        assert_eq!(dirty, 2);
    }

    #[test]
    fn unwrap_sites_skips_inner_cfg_test_files() {
        assert_eq!(
            unwrap_sites("#![cfg(test)]\nfn t() { let v = Some(1).unwrap(); }\n"),
            0
        );
    }

    #[test]
    fn scan_set_covers_the_closed_tree_list() {
        assert!(SCAN_TREES.contains(&"xtask/src"));
        assert!(SCAN_TREES.contains(&"protocol/src"));
        assert!(PANIC_TREES.is_empty());
    }

    #[test]
    fn declared_test_count_comes_from_the_sources() {
        let sources = vec![
            SourceFile {
                path: "xtask/src/a.rs".to_string(),
                content: "#[test]\nfn a() {}\n#[test]\nfn b() {}\n".to_string(),
            },
            SourceFile {
                path: "xtask/src/b.rs".to_string(),
                content: "fn nothing_here() {}\n".to_string(),
            },
        ];
        assert_eq!(count_tests_in(&sources), 2);
    }

    #[test]
    fn a_test_attribute_in_a_string_fixture_is_not_counted() {
        let sources = vec![SourceFile {
            path: "xtask/src/a.rs".to_string(),
            content: "fn fixture() -> &str {\n    \"#[test]\\nfn ghost() {}\\n\"\n}\n".to_string(),
        }];
        assert_eq!(count_tests_in(&sources), 0);
    }

    #[test]
    fn a_raw_string_hides_its_own_text_but_not_the_tests_after_it() {
        let sources = vec![SourceFile {
            path: "xtask/src/a.rs".to_string(),
            content: concat!(
                "const FIXTURE: &str = r#\"{\"a\":\"b\",\"c\":\"#[test]\"}\"#;\n",
                "const WIDE: &str = r##\"quote \" inside, and #[test] too\"##;\n",
                "#[cfg(test)]\nmod tests {\n    #[test]\n    fn after_raw_strings() {}\n}\n",
            )
            .to_string(),
        }];
        assert_eq!(count_tests_in(&sources), 1);
    }

    #[test]
    fn an_identifier_that_starts_like_a_raw_string_is_not_one() {
        let sources = vec![SourceFile {
            path: "xtask/src/a.rs".to_string(),
            content: "fn red() { let r = 1; }\n#[test]\nfn counted() {}\n".to_string(),
        }];
        assert_eq!(count_tests_in(&sources), 1);
    }

    #[test]
    fn scan_set_holds_every_rust_source_in_the_repo() {
        let mut paths = Vec::new();
        walk_rust(std::path::Path::new(env!("CARGO_MANIFEST_DIR")), &mut paths);
        assert!(!paths.is_empty());
        for path in paths {
            let relative = relative_from_repo(&path);
            assert!(
                scanned_tree(&relative),
                "{relative} sits outside SCAN_TREES, so no law would ever read it"
            );
        }
    }

    fn relative_from_repo(path: &std::path::Path) -> String {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo = manifest.parent().unwrap_or(manifest);
        path.strip_prefix(repo)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn walk_rust(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_rust(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
}
