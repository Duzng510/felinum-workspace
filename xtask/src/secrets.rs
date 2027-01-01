//! Scanning of tracked files for credentials and machine paths. The first slice covers the raw
//! form; the compacted/base64/wrapped forms arrive with the secret-slot row.

use crate::laws::RedCase;
use crate::snapshot::{Snapshot, SourceFile};

pub struct Scan {
    pub name: &'static str,
    pub owner_row: &'static str,
    pub check: fn(&Snapshot) -> Vec<String>,
    pub reds: &'static [RedCase],
}

pub const SCANS: &[Scan] = &[
    Scan {
        name: "secrets",
        owner_row: "T003",
        check: credentials,
        reds: &[
            RedCase {
                name: "provider token in a tracked file",
                plant: plant_token,
            },
            RedCase {
                name: "assignment secret in a tracked file",
                plant: plant_assignment,
            },
            RedCase {
                name: "private key block in a tracked file",
                plant: plant_private_key,
            },
        ],
    },
    Scan {
        name: "machine-paths",
        owner_row: "T003",
        check: machine_paths,
        reds: &[
            RedCase {
                name: "home path in a tracked file",
                plant: plant_home_path,
            },
            RedCase {
                name: "tracked dotenv file",
                plant: plant_dotenv,
            },
            RedCase {
                name: "relative path escaping the repo root",
                plant: plant_escape,
            },
        ],
    },
];

/// Marker prefixes of provider and forge credentials. A marker only counts when a long token body
/// follows it, so prose that merely contains the same letters stays clean.
const TOKEN_MARKERS: &[&str] = &[
    "ghp_",
    "github_pat_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "sk-proj-",
    "sk-ant-",
    "sk-",
    "AIza",
    "AKIA",
    "ASIA",
    "ya29.",
    "ya_z0.",
    "npm_",
    "dop_v1_",
    "sq0atp-",
    "smith-cli-key-",
    "pypi-AgEIcHlwaS5vcmc",
];

const SECRET_KEY_WORDS: &[&str] = &[
    "token",
    "secret",
    "apikey",
    "api_key",
    "api-key",
    "password",
    "passwd",
    "access_key",
    "accesskey",
    "access_token",
    "refresh_token",
    "client_secret",
    "private_key",
    "auth",
];

const HOME_PATHS: &[&str] = &["/home/", "/Users/", "/mnt/c/", "/mnt/home/", "/mnt/users/"];
const TEMP_PATHS: &[&str] = &["/tmp/", "/var/tmp/", "/private/tmp/"];
const ESCAPE: &str = "../";

// Split so no single line of this file holds both halves: a detector that matched itself would make
// the gate permanently red. `the_scanner_source_is_clean_under_its_own_scan` enforces that.
const KEY_BEGIN: &str = "-----BEGIN";
const KEY_LABEL: &str = "PRIVATE KEY";

fn credential_findings(content: &str) -> Vec<String> {
    let mut findings = Vec::new();
    for (number, line) in content.lines().enumerate() {
        let line_number = number + 1;
        if line.contains(KEY_BEGIN) && line.contains(KEY_LABEL) {
            findings.push(format!("line {line_number}: private key block"));
            continue;
        }
        for marker in TOKEN_MARKERS {
            if token_body_length(line, marker) >= 16 {
                findings.push(format!("line {line_number}: credential marker `{marker}`"));
                break;
            }
        }
        if assignment_secret(line) {
            findings.push(format!("line {line_number}: secret assignment"));
        }
    }
    findings
}

/// The longest run of token characters that follows any occurrence of `marker`.
fn token_body_length(line: &str, marker: &str) -> usize {
    let mut best = 0;
    let mut search_from = 0;
    while let Some(offset) = line[search_from..].find(marker) {
        let start = search_from + offset + marker.len();
        let length = line[start..]
            .chars()
            .take_while(|ch| is_token_char(*ch))
            .count();
        best = best.max(length);
        search_from = start;
    }
    best
}

fn is_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '+' | '/' | '=')
}

fn assignment_secret(line: &str) -> bool {
    let Some(separator) = line.find(['=', ':']) else {
        return false;
    };
    let key = line[..separator]
        .trim()
        .trim_start_matches(['-', '*', '#', '`', ' ', '\t'])
        .trim_end_matches(['`', ' ', '\t'])
        .to_lowercase();
    if !SECRET_KEY_WORDS.iter().any(|word| key.ends_with(word)) {
        return false;
    }
    let value = line[separator + 1..]
        .trim()
        .trim_matches(['"', '\'', '`', ' ', ','])
        .trim_end_matches(['.', ';', ')', '}']);
    value.len() >= 20 && value.chars().all(is_token_char)
}

fn machine_path_findings(path: &str, content: &str) -> Vec<String> {
    let mut findings = Vec::new();
    if dotenv_tracked(path) {
        findings.push("tracked dotenv file".to_string());
    }
    let mut escapes = 0;
    for (number, line) in content.lines().enumerate() {
        let line_number = number + 1;
        for prefix in HOME_PATHS.iter().chain(TEMP_PATHS.iter()) {
            if named_path_present(line, prefix) {
                findings.push(format!("line {line_number}: machine path `{prefix}...`"));
            }
        }
        if line.contains("C:\\") && named_path_present(line, "C:\\") {
            findings.push(format!("line {line_number}: windows absolute path"));
        }
        if let Some(depth) = escape_depth(line) {
            escapes = escapes.max(depth);
        }
    }
    if escapes > directory_depth(path) {
        findings.push(format!(
            "relative path escapes the repo root: reaches {escapes} level(s) above its own directory"
        ));
    }
    findings
}

fn dotenv_tracked(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == ".env" || (name.starts_with(".env.") && name != ".env.example")
}

/// `true` when the prefix is followed by a name character. Law text that quotes the rule with an
/// ellipsis (`/home/...`) names no account and stays clean.
fn named_path_present(line: &str, prefix: &str) -> bool {
    let mut search_from = 0;
    while let Some(offset) = line[search_from..].find(prefix) {
        let after = search_from + offset + prefix.len();
        if line[after..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
        {
            return true;
        }
        search_from = after;
    }
    false
}

/// How many `../` steps a line walks, counted on the longest run that resolves to a target name.
/// A run ending in punctuation (`../..` in backticks) quotes the rule instead of naming a path.
fn escape_depth(line: &str) -> Option<usize> {
    let mut best = 0;
    let mut cursor = 0;
    while let Some(offset) = line[cursor..].find(ESCAPE) {
        let mut start = cursor + offset;
        let mut depth = 0;
        while line[start..].starts_with(ESCAPE) {
            depth += 1;
            start += ESCAPE.len();
        }
        let names_a_target = line[start..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        if names_a_target {
            best = best.max(depth);
        }
        cursor = start.max(cursor + 1);
    }
    if best > 0 { Some(best) } else { None }
}

fn directory_depth(path: &str) -> usize {
    path.rfind('/')
        .map_or(0, |index| path[..index].matches('/').count() + 1)
}

pub fn credentials(snap: &Snapshot) -> Vec<String> {
    let mut findings = Vec::new();
    for file in &snap.tracked {
        for finding in credential_findings(&file.content) {
            findings.push(format!("{} {finding}", file.path));
        }
    }
    findings
}

pub fn machine_paths(snap: &Snapshot) -> Vec<String> {
    let mut findings = Vec::new();
    for file in &snap.tracked {
        for finding in machine_path_findings(&file.path, &file.content) {
            findings.push(format!("{} {finding}", file.path));
        }
    }
    findings
}

fn plant_tracked(snap: &mut Snapshot, path: &str, content: &str) {
    snap.tracked.push(SourceFile {
        path: path.to_string(),
        content: content.to_string(),
    });
}

// The fixtures are assembled rather than written out, so this file carries no credential, key header
// or machine path of its own: the scan that judges every tracked file also passes on the scanner.
fn plant_token(snap: &mut Snapshot) {
    plant_tracked(
        snap,
        "docs/notes.md",
        &format!("the backend key is ghp_{}\n", "a".repeat(36)),
    );
}

fn plant_assignment(snap: &mut Snapshot) {
    plant_tracked(
        snap,
        "docs/notes.md",
        &format!("access_token: \"{}\"\n", "B".repeat(32)),
    );
}

fn plant_private_key(snap: &mut Snapshot) {
    let header = format!("{KEY_BEGIN} OPENSSH {KEY_LABEL}-----\n");
    plant_tracked(snap, "docs/notes.md", &format!("{header}base64body\n"));
}

fn plant_home_path(snap: &mut Snapshot) {
    let line = format!("run it from {}operator/dev/app\n", HOME_PATHS[0]);
    plant_tracked(snap, "docs/notes.md", &line);
}

fn plant_dotenv(snap: &mut Snapshot) {
    plant_tracked(snap, ".env", "MODEL_TOKEN=unused\n");
}

fn plant_escape(snap: &mut Snapshot) {
    let steps = ESCAPE.repeat(3);
    let line = format!("compare with {}etc/passwd for the layout\n", steps);
    plant_tracked(snap, "docs/notes.md", &line);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracked(path: &str, content: &str) -> Snapshot {
        Snapshot {
            tracked: vec![SourceFile {
                path: path.to_string(),
                content: content.to_string(),
            }],
            ..Snapshot::probe()
        }
    }

    #[test]
    fn every_scan_fails_on_its_own_planted_error() {
        for scan in SCANS {
            for case in scan.reds {
                let mut snap = Snapshot::probe();
                (case.plant)(&mut snap);
                assert!(
                    !(scan.check)(&snap).is_empty(),
                    "{} did not catch {}",
                    scan.name,
                    case.name
                );
            }
        }
    }

    #[test]
    fn clean_probe_snapshot_passes_every_scan() {
        let snap = Snapshot::probe();
        for scan in SCANS {
            assert!(
                (scan.check)(&snap).is_empty(),
                "{} reported findings on a clean snapshot",
                scan.name
            );
        }
    }

    #[test]
    fn credential_markers_need_a_token_sized_body() {
        let flagged = credential_findings(&format!("export KEY=ghp_{} end\n", "a".repeat(20)));
        assert!(flagged.iter().any(|f| f.contains("ghp_")));
        assert!(credential_findings("the task-list and risk-analysis docs\n").is_empty());
    }

    #[test]
    fn secret_assignments_are_reported_and_placeholders_are_not() {
        assert!(assignment_secret(&format!("api_key = {}", "b".repeat(24))));
        assert!(
            credential_findings(&format!("api_key = \"{}\"\n", "b".repeat(24)))
                .iter()
                .any(|f| f.contains("secret assignment"))
        );
        for prose in [
            "token: <paste the value>",
            "token: $PROVIDER_TOKEN",
            "The token is short",
            "let mut tokens = Vec::new();",
        ] {
            assert!(
                credential_findings(&format!("{prose}\n")).is_empty(),
                "false positive on {prose:?}"
            );
        }
    }

    #[test]
    fn quoted_law_prose_is_not_a_machine_path() {
        let line = "No `/home/...`, `/Users/...`, `C:\\...`, `/tmp/...`, `.env`, tokens.\n";
        assert!(machine_path_findings("docs/HOUSE_RULES.md", line).is_empty());
        let home = format!("build ran in {}owner/dev/app\n", HOME_PATHS[0]);
        assert!(!machine_path_findings("docs/HOUSE_RULES.md", &home).is_empty());
        let temp = format!("scratch in {}run-7\n", TEMP_PATHS[0]);
        assert!(!machine_path_findings("docs/HOUSE_RULES.md", &temp).is_empty());
        let windows = "on C:\\dev\\app on C:\\Users\\dev\\app\n";
        assert!(!machine_path_findings("docs/HOUSE_RULES.md", windows).is_empty());
    }

    #[test]
    fn a_relative_path_may_cross_the_repo_but_not_leave_it() {
        let inside = format!("include_str!(\"{}docs/TASKS.md\");\n", ESCAPE.repeat(2));
        assert!(machine_path_findings("xtask/src/laws.rs", &inside).is_empty());
        let outside = format!("include_str!(\"{}secrets/token\");\n", ESCAPE.repeat(3));
        assert!(!machine_path_findings("xtask/src/laws.rs", &outside).is_empty());
        let shallow = format!("see {}elsewhere\n", ESCAPE);
        assert!(!machine_path_findings("README.md", &shallow).is_empty());
    }

    #[test]
    fn findings_name_the_file_they_came_from() {
        let token = format!("the backend key is ghp_{}\n", "a".repeat(36));
        let findings = credentials(&tracked("docs/leaks.md", &token));
        assert_eq!(findings.len(), 1);
        assert!(
            findings[0].starts_with("docs/leaks.md line 1:"),
            "finding does not name the file: {findings:?}"
        );
        let home = format!("scratch in {}owner/dev/app\n", HOME_PATHS[0]);
        let findings = machine_paths(&tracked("notes.md", &home));
        assert_eq!(findings.len(), 1);
        assert!(
            findings[0].starts_with("notes.md line 1:"),
            "finding does not name the file: {findings:?}"
        );
    }

    #[test]
    fn a_quoted_escape_quotes_the_rule_rather_than_naming_a_path() {
        let quote = "no paths escaping the repo root (`../..`).\n";
        assert!(machine_path_findings("AGENTS.md", quote).is_empty());
        let real = format!("open {}{}out/token\n", ESCAPE, ESCAPE);
        assert!(!machine_path_findings("AGENTS.md", &real).is_empty());
    }

    #[test]
    fn law_prose_in_the_entry_files_passes_the_scan() {
        let house = include_str!("../../docs/HOUSE_RULES.md");
        let agents = include_str!("../../AGENTS.md");
        for (path, text) in [("docs/HOUSE_RULES.md", house), ("AGENTS.md", agents)] {
            assert!(
                credential_findings(text).is_empty(),
                "{path} would be reported for credentials: {:?}",
                credential_findings(text)
            );
            assert!(
                machine_path_findings(path, text).is_empty(),
                "{path} would be reported for machine paths: {:?}",
                machine_path_findings(path, text)
            );
        }
    }

    #[test]
    fn dotenv_is_reported_but_the_example_is_not() {
        assert!(dotenv_tracked(".env"));
        assert!(dotenv_tracked("desktop/.env.local"));
        assert!(!dotenv_tracked(".env.example"));
    }

    #[test]
    fn the_scanner_source_is_clean_under_its_own_scan() {
        let own = include_str!("secrets.rs");
        assert!(
            credential_findings(own).is_empty(),
            "credentials reported itself: {:?}",
            credential_findings(own)
        );
        assert!(
            machine_path_findings("xtask/src/secrets.rs", own).is_empty(),
            "machine paths reported itself: {:?}",
            machine_path_findings("xtask/src/secrets.rs", own)
        );
    }
}
