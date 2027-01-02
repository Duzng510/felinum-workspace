//! Law #12: the palette a screen is drawn with is pinned by value, not only by name.
//!
//! A structural token test asks whether `--color-surface` exists, so it stays green while the
//! surface drifts from `#0f1218` to a greener grey. This pin stores a digest of every value written
//! next to a `--color-` name in `desktop/src`, so a re-tint, an added token and a dropped token each
//! read red on their own line. The pin is a lockfile for the palette: `theme-pin --write` is the only
//! thing that rewrites it, and the gate never does.

use crate::snapshot::{Snapshot, SourceFile};
use protocol::sha256::sha256_hex;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

/// Where the palette lives. Any other tree cannot declare a token the law has to track.
pub const PALETTE_TREE: &str = "desktop/src";
/// The pin itself. A tracked file so CI and a local run read the same bytes.
pub const PIN_PATH: &str = "tools/theme_pin.txt";
/// Only this prefix is a palette token. Spacing, shadows and sizes are structural and stay outside
/// the law, which is what the law says it covers.
pub const TOKEN_PREFIX: &str = "--color-";

const HEADER: &str = "# Palette pin (law #12): one line per `--color-` declaration, sorted.\n\
# Format: <path> <token> <sha256 of the value exactly as written>.\n\
# Regenerate with `cargo run -p xtask -- theme-pin --write`; the gate only reads this file.\n";

/// One `--color-` declaration: where it is written, its name and the value text as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub path: String,
    pub name: String,
    pub value: String,
}

impl Declaration {
    fn key(&self) -> String {
        format!(
            "{} {} {}",
            self.path,
            self.name,
            sha256_hex(self.value.as_bytes())
        )
    }
}

/// Law entry point: compares the declarations in the snapshot against the pin in the snapshot.
pub fn check(snap: &Snapshot) -> Vec<String> {
    let declarations = declarations_from(&snap.tracked);
    let pin = snap
        .tracked
        .iter()
        .find(|file| file.path == PIN_PATH)
        .map(|file| file.content.clone());
    findings(&declarations, pin.as_deref())
}

/// What the palette and the pin disagree about. An unpinned token and a token the pin still holds
/// are both findings, so coverage cannot be widened or narrowed by editing one side.
pub fn findings(declarations: &[Declaration], pin: Option<&str>) -> Vec<String> {
    if pin.is_none() {
        if declarations.is_empty() {
            return Vec::new();
        }
        return vec![format!(
            "{PIN_PATH} is missing while {PALETTE_TREE} declares {} `--color-` token(s)",
            declarations.len()
        )];
    }

    let mut declared: BTreeMap<(String, String), BTreeMap<String, usize>> = BTreeMap::new();
    for declaration in declarations {
        *declared
            .entry((declaration.path.clone(), declaration.name.clone()))
            .or_default()
            .entry(sha256_hex(declaration.value.as_bytes()))
            .or_insert(0) += 1;
    }
    let mut pinned: BTreeMap<(String, String), BTreeMap<String, usize>> = BTreeMap::new();
    for entry in parse(pin.unwrap_or_default()) {
        let (path, name, digest) = split_key(&entry);
        if path.is_empty() || name.is_empty() || digest.is_empty() {
            continue;
        }
        *pinned
            .entry((path, name))
            .or_default()
            .entry(digest)
            .or_insert(0) += 1;
    }

    let mut findings = Vec::new();
    let mut tokens: Vec<&(String, String)> = declared.keys().chain(pinned.keys()).collect();
    tokens.sort_unstable();
    tokens.dedup();
    for token in tokens {
        let (path, name) = (&token.0, &token.1);
        match (declared.get(token), pinned.get(token)) {
            (Some(_), None) => findings.push(format!(
                "{path} {name}: not pinned (cargo run -p xtask -- theme-pin --write)"
            )),
            (None, Some(_)) => {
                findings.push(format!("{path} {name}: pinned token is no longer declared"))
            }
            (Some(here), Some(there)) if here == there => {}
            (Some(here), Some(there)) => {
                let declared_digests: Vec<&String> =
                    here.keys().filter(|d| !there.contains_key(*d)).collect();
                let pinned_digests: Vec<&String> =
                    there.keys().filter(|d| !here.contains_key(*d)).collect();
                if declared_digests.is_empty() && pinned_digests.is_empty() {
                    findings.push(format!(
                        "{path} {name}: declared {} time(s), pinned {}",
                        here.values().sum::<usize>(),
                        there.values().sum::<usize>()
                    ));
                } else {
                    findings.push(format!(
                        "{path} {name}: value changed since {PIN_PATH} was written"
                    ));
                }
            }
            (None, None) => {}
        }
    }
    findings
}

fn split_key(key: &str) -> (String, String, String) {
    let mut parts = key.splitn(3, ' ');
    (
        parts.next().unwrap_or("").to_string(),
        parts.next().unwrap_or("").to_string(),
        parts.next().unwrap_or("").to_string(),
    )
}

/// The pin's `path token digest` lines, comments ignored.
pub fn parse(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Every declaration in the CSS files of the palette tree, in the order the files sort.
pub fn declarations_from(files: &[SourceFile]) -> Vec<Declaration> {
    let mut sources: Vec<&SourceFile> = files
        .iter()
        .filter(|file| is_palette_file(&file.path))
        .collect();
    sources.sort_by(|left, right| left.path.cmp(&right.path));
    sources
        .iter()
        .flat_map(|file| declarations_in(&file.path, &file.content))
        .collect()
}

fn is_palette_file(path: &str) -> bool {
    path.starts_with(PALETTE_TREE) && path.ends_with(".css")
}

fn declarations_in(path: &str, content: &str) -> Vec<Declaration> {
    let mut found = Vec::new();
    for line in content.lines() {
        let mut offset = 0;
        while let Some(at) = line[offset..].find(TOKEN_PREFIX) {
            let start = offset + at;
            let end = start
                + TOKEN_PREFIX.len()
                + line[start + TOKEN_PREFIX.len()..]
                    .chars()
                    .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                    .count();
            let name = line[start..end].to_string();
            let tail = line[end..].trim_start();
            if let Some(rest) = tail.strip_prefix(':') {
                let value = rest
                    .split([';', '}'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_end_matches('/')
                    .trim()
                    .to_string();
                if !value.is_empty() {
                    found.push(Declaration {
                        path: path.to_string(),
                        name,
                        value,
                    });
                }
            }
            offset = end;
        }
    }
    found
}

/// The bytes that belong in the pin for these declarations.
pub fn pin_text(declarations: &[Declaration]) -> String {
    let mut keys: Vec<String> = declarations.iter().map(Declaration::key).collect();
    keys.sort_unstable();
    let mut out = String::from(HEADER);
    for key in keys {
        out.push_str(&key);
        out.push('\n');
    }
    out
}

/// `cargo run -p xtask -- theme-pin [--write]`: report drift or rewrite the pin from the tree.
pub fn command(write: bool) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let files = match read_palette_tree(&root) {
        Ok(files) => files,
        Err(why) => {
            eprintln!("theme-pin: {why}");
            return ExitCode::FAILURE;
        }
    };
    let declarations = declarations_from(&files);
    if declarations.is_empty() {
        println!("theme-pin: no `{TOKEN_PREFIX}` declarations under {PALETTE_TREE}");
        return ExitCode::SUCCESS;
    }
    let wanted = pin_text(&declarations);
    let target = root.join(PIN_PATH);
    let current = std::fs::read_to_string(&target).unwrap_or_default();
    if !write {
        if current == wanted {
            println!(
                "theme-pin: {PIN_PATH} matches {PALETTE_TREE} ({} token(s))",
                declarations.len()
            );
            return ExitCode::SUCCESS;
        }
        eprintln!("theme-pin: {PIN_PATH} is stale for {PALETTE_TREE}");
        return ExitCode::FAILURE;
    }
    if let Some(parent) = target.parent()
        && let Err(why) = std::fs::create_dir_all(parent)
    {
        eprintln!("theme-pin: {PIN_PATH} not writable: {why}");
        return ExitCode::FAILURE;
    }
    match std::fs::write(&target, &wanted) {
        Ok(()) => {
            println!(
                "theme-pin: wrote {PIN_PATH} with {} token(s)",
                declarations.len()
            );
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("theme-pin: {PIN_PATH} not writable: {why}");
            ExitCode::FAILURE
        }
    }
}

fn read_palette_tree(root: &Path) -> Result<Vec<SourceFile>, String> {
    let mut files = Vec::new();
    walk(&root.join(PALETTE_TREE), root, &mut files);
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<SourceFile>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out);
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "css") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(relative) = path.strip_prefix(root).ok() else {
            continue;
        };
        out.push(SourceFile {
            path: relative.to_string_lossy().replace('\\', "/"),
            content,
        });
    }
}

pub fn plant_unpinned_token(snap: &mut Snapshot) {
    snap.tracked.push(css_fixture(
        "desktop/src/styles/extra.css",
        ":root {\n  --color-unsaved: #101010;\n}\n",
    ));
}

pub fn plant_retinted_token(snap: &mut Snapshot) {
    snap.tracked.push(css_fixture(
        "desktop/src/styles/theme.css",
        ":root {\n  --color-surface: #101218;\n}\n",
    ));
    snap.tracked.push(SourceFile {
        path: PIN_PATH.to_string(),
        content: format!(
            "{HEADER}desktop/src/styles/theme.css --color-surface {}\n",
            sha256_hex(b"#0f1218")
        ),
    });
}

pub fn plant_dropped_token(snap: &mut Snapshot) {
    snap.tracked.push(css_fixture(
        "desktop/src/styles/theme.css",
        ":root {\n  --color-surface: #0f1218;\n}\n",
    ));
    snap.tracked.push(SourceFile {
        path: PIN_PATH.to_string(),
        content: format!(
            "{HEADER}desktop/src/styles/theme.css --color-surface {}\n\
             desktop/src/styles/theme.css --color-vanished {}\n",
            sha256_hex(b"#0f1218"),
            sha256_hex(b"#123456")
        ),
    });
}

fn css_fixture(path: &str, content: &str) -> SourceFile {
    SourceFile {
        path: path.to_string(),
        content: content.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> SourceFile {
        css_fixture(
            "desktop/src/styles/theme.css",
            "@theme {\n  --color-bg: #0a0c10;\n  --color-surface: #0f1218;\n}\n\
             html[data-theme=\"light\"] {\n  --color-bg: #eef0f4;\n}\n\
             .shell { background: var(--color-surface); border: 1px solid var(--color-line); }\n",
        )
    }

    #[test]
    fn a_use_of_a_token_is_not_a_declaration() {
        let found = declarations_from(&[theme()]);
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|d| d.name.starts_with(TOKEN_PREFIX)));
        assert_eq!(found[0].name, "--color-bg");
        assert_eq!(found[0].value, "#0a0c10;".trim_end_matches(';'));
        assert_eq!(found[2].value, "#eef0f4");
    }

    #[test]
    fn a_matching_pin_reports_nothing() {
        let declarations = declarations_from(&[theme()]);
        let pin = pin_text(&declarations);
        assert_eq!(findings(&declarations, Some(&pin)), Vec::<String>::new());
    }

    #[test]
    fn an_added_token_without_a_pin_line_reddens() {
        let declarations = declarations_from(&[theme()]);
        let mut stale = pin_text(&declarations);
        let lines: Vec<&str> = stale
            .lines()
            .filter(|l| !l.contains("--color-bg"))
            .collect();
        stale = format!("{}\n", lines.join("\n"));
        let report = findings(&declarations, Some(&stale));
        assert!(
            report
                .iter()
                .any(|line| line.contains("--color-bg") && line.contains("not pinned")),
            "{report:?}"
        );
    }

    #[test]
    fn a_reretinted_token_reddens_even_though_the_name_is_pinned() {
        let declarations = declarations_from(&[theme()]);
        let mut other = declarations.clone();
        for declaration in &mut other {
            if declaration.name == "--color-surface" {
                declaration.value = "#0f1219".to_string();
            }
        }
        let pin = pin_text(&declarations);
        let report = findings(&other, Some(&pin));
        assert_eq!(
            report,
            vec!["desktop/src/styles/theme.css --color-surface: value changed since tools/theme_pin.txt was written".to_string()]
        );
    }

    #[test]
    fn a_pinned_token_that_stopped_being_declared_reddens() {
        let declarations = declarations_from(&[theme()]);
        let shrunken: Vec<Declaration> = declarations
            .iter()
            .filter(|d| d.name != "--color-surface")
            .cloned()
            .collect();
        let report = findings(&shrunken, Some(&pin_text(&declarations)));
        assert_eq!(
            report,
            vec![
                "desktop/src/styles/theme.css --color-surface: pinned token is no longer declared"
                    .to_string()
            ]
        );
    }

    #[test]
    fn a_palette_without_any_pin_file_reddens() {
        let declarations = declarations_from(&[theme()]);
        let report = findings(&declarations, None);
        assert_eq!(report.len(), 1);
        assert!(report[0].contains("is missing"), "{report:?}");
    }

    #[test]
    fn css_outside_the_palette_tree_is_not_a_palette() {
        let mut file = theme();
        file.path = "docs/prototype/theme.css".to_string();
        assert!(declarations_from(&[file]).is_empty());
    }

    #[test]
    fn pin_lines_are_sorted_and_comment_lines_ignored() {
        let declarations = declarations_from(&[theme()]);
        let text = pin_text(&declarations);
        let entries = parse(&text);
        assert_eq!(entries.len(), 3);
        let mut sorted = entries.clone();
        sorted.sort();
        assert_eq!(entries, sorted);
    }
}
