//! The `#[cfg]` half of the platform rule: the repository builds Linux and nothing else, so a Rust source
//! tree may not branch on a target it will never compile for.
//!
//! Two directions are measured. The scan set is a closed list, and a crate whose tree is missing from that
//! list is a blind spot rather than a clean tree — so a tree holding Rust source that the list does not name
//! is a finding. And inside the listed trees, a `cfg` predicate naming a non-Linux target is a finding,
//! because the code behind that branch is never compiled here, never tested here, and stays in the tree
//! looking like support for a platform the repository refuses.
//!
//! The other half — `OS_ALLOWED`, read two ways against the cfgs a tree actually carries — arrives with the
//! row that writes that table. Prose in a doc comment and text inside a string literal name no target: only
//! what the compiler would evaluate as a `cfg` predicate is read, which is what lets this module and the
//! spec discuss a Windows branch without reddening the check.

use crate::laws::{RedCase, SCAN_TREES, counted_tree, scanned_tree};
use crate::snapshot::Snapshot;

/// Roots outside the Rust lane, named by the spec's layout section. `mcp/media/src` is a server with its own
/// dependency tree; a glob that swept it would redden this check for code no Rust lane owns.
const OUTSIDE_RUST_LANE: &[&str] = &["mcp/", "skills/", "bench/", "desktop/src/"];

/// The bare predicates a target may carry. `unix` is absent because Linux satisfies it; `windows` is here
/// because nothing this repository builds is.
const NON_LINUX: &[&str] = &["windows", "macos", "ios", "wasm32", "wasm", "wasi"];

/// The `cfg` keys this half reads, each with the values a Linux build can take.
const KEYS: &[(&str, &[&str])] = &[("target_os", &["linux"]), ("target_family", &["unix"])];

pub fn check(snap: &Snapshot) -> Vec<String> {
    let mut found = unlisted_trees(snap);
    if snap.sources.is_empty() {
        found.push("law #1 read no Rust source, so no platform branch was checked".to_string());
        return found;
    }
    for source in &snap.sources {
        if !(scanned_tree(&source.path) || counted_tree(&source.path)) {
            continue;
        }
        for (line, finding) in branch_findings(&source.content) {
            found.push(format!("{}:{line}: {finding}", source.path));
        }
    }
    found
}

/// Every `<crate>/src` tree holding a `.rs` file on disk, minus the roots outside the Rust lane.
fn trees_on_disk(snap: &Snapshot) -> Vec<String> {
    let mut trees: Vec<String> = Vec::new();
    for path in &snap.repo_files {
        if !path.ends_with(".rs") || OUTSIDE_RUST_LANE.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        let Some(tree) = src_tree(path) else { continue };
        if !trees.contains(&tree) {
            trees.push(tree);
        }
    }
    trees.sort();
    trees
}

/// The `<crate>/src` prefix of a path, or `None` when the file sits outside a source tree — a test target
/// beside `src/`, a build script, or a file at the crate root.
fn src_tree(path: &str) -> Option<String> {
    let mut kept: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if kept.last().is_some_and(|last| *last == "src") {
            break;
        }
        kept.push(part);
    }
    kept.last()
        .filter(|last| **last == "src")
        .map(|_| kept.join("/"))
}

fn unlisted_trees(snap: &Snapshot) -> Vec<String> {
    trees_on_disk(snap)
        .into_iter()
        .filter(|tree| !SCAN_TREES.contains(&tree.as_str()))
        .map(|tree| {
            format!("{tree} holds Rust source and is outside SCAN_TREES, so law #1 never reads it")
        })
        .collect()
}

/// One finding per `cfg` predicate in `content` that names a target this repository does not build, with
/// the line its attribute began on.
pub fn branch_findings(content: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (line, attribute) in attributes(content) {
        if let Some(finding) = branch(&attribute) {
            found.push((line, finding));
        }
    }
    found
}

/// The text inside each `#[...]` and `#![...]`, with the line its `#` sits on. Comments, block comments and
/// literals are walked past, so a doc comment quoting a Windows branch is not an attribute.
fn attributes(content: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = content.chars().collect();
    let mut found = Vec::new();
    let mut index = 0usize;
    let mut line = 1usize;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            '\n' => {
                line += 1;
                index += 1;
            }
            '/' if chars.get(index + 1) == Some(&'/') => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '/' if chars.get(index + 1) == Some(&'*') => {
                index = block_comment_end(&chars, index, &mut line);
            }
            '"' => index = string_end(&chars, index, None),
            'r' if raw_string_head(&chars, index).is_some() => {
                let hashes = raw_string_head(&chars, index).unwrap_or(0);
                index = string_end(&chars, index, Some(hashes));
            }
            '\'' => index = char_end(&chars, index),
            '#' if chars.get(index + 1) == Some(&'[') || chars.get(index + 1) == Some(&'!') => {
                let open = index
                    + if chars.get(index + 1) == Some(&'!') {
                        3
                    } else {
                        2
                    };
                let (end, text) = capture(&chars, open);
                found.push((line, text));
                index = end;
            }
            _ => index += 1,
        }
    }
    found
}

fn block_comment_end(chars: &[char], start: usize, line: &mut usize) -> usize {
    let mut index = start + 2;
    let mut nesting = 1usize;
    while index < chars.len() && nesting > 0 {
        if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
            nesting += 1;
            index += 2;
        } else if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
            nesting -= 1;
            index += 2;
        } else {
            if chars[index] == '\n' {
                *line += 1;
            }
            index += 1;
        }
    }
    index
}

/// Read forward to the bracket closing an attribute, keeping the nesting of brackets and parens so an
/// inner `cfg(...)` list closes where the attribute does. Newlines become spaces, since a finding quotes
/// the predicate and not the layout.
fn capture(chars: &[char], open: usize) -> (usize, String) {
    let mut depth = 1usize;
    let mut index = open;
    let mut text = String::new();
    while index < chars.len() {
        let ch = chars[index];
        if starts_literal(chars, index) {
            let end = string_end(chars, index, raw_string_head(chars, index));
            text.extend(&chars[index..end.min(chars.len())]);
            index = end;
            continue;
        }
        match ch {
            '(' | '[' | '{' => {
                depth += 1;
                text.push(ch);
                index += 1;
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return (index + 1, text);
                }
                text.push(ch);
                index += 1;
            }
            '\n' => {
                text.push(' ');
                index += 1;
            }
            _ => {
                text.push(ch);
                index += 1;
            }
        }
    }
    (index, text)
}

/// Whether a `cfg` or `cfg_attr` attribute in `text` names a target this repository does not build for.
fn branch(text: &str) -> Option<String> {
    let body = text
        .strip_prefix("cfg")
        .or_else(|| text.strip_prefix("cfg_attr"))?
        .trim_start();
    let tokens = tokens(body);
    let mut negated: Vec<bool> = Vec::new();
    let mut pending_not = false;
    let mut index = 0usize;
    while index < tokens.len() {
        match &tokens[index] {
            Token::Word(word)
                if word == "not" && matches!(tokens.get(index + 1), Some(Token::Open)) =>
            {
                pending_not = true;
            }
            Token::Open => {
                negated.push(pending_not);
                pending_not = false;
            }
            Token::Close => {
                negated.pop();
            }
            Token::Word(word) => {
                if negated.iter().any(|flag| *flag) {
                    if let Some(finding) = refusal(word) {
                        return Some(format!(
                            "#[cfg(not(…))] gates out {word}, which only ever takes one way on a Linux-only tree: {finding}"
                        ));
                    }
                } else if let Some(finding) = branch_on(word, &tokens, index) {
                    return Some(finding);
                }
            }
            Token::Text(_) | Token::Symbol(_) => {}
        }
        index += 1;
    }
    None
}

/// The refusal for a predicate token that is not under `not`.
fn branch_on(word: &str, tokens: &[Token], index: usize) -> Option<String> {
    if NON_LINUX.contains(&word) {
        return Some(format!(
            "#[cfg] branches on {word}, which is not a target this repository builds for"
        ));
    }
    let (_, allowed) = KEYS.iter().find(|(key, _)| *key == word)?;
    match value_after(tokens, index) {
        Some(value) if allowed.contains(&value.as_str()) => None,
        Some(value) => Some(format!(
            "#[cfg] branches on {word} = \"{value}\", which is not a target this repository builds for"
        )),
        // A key with no value compares against nothing the law can read; any branch on a platform axis is
        // still a branch, so it is refused rather than assumed clean.
        None => Some(format!(
            "#[cfg] branches on {word} without a value this law can read; Linux is the only target"
        )),
    }
}

/// What a token under `not` would mean if the branch were taken.
fn refusal(word: &str) -> Option<String> {
    if NON_LINUX.contains(&word) || KEYS.iter().any(|(key, _)| *key == word) {
        return Some(format!("{word} names a platform branch"));
    }
    matches!(word, "unix" | "linux")
        .then(|| "the supported target is the one being gated out".to_string())
}

/// The string a `key = "value"` predicate carries.
fn value_after(tokens: &[Token], index: usize) -> Option<String> {
    match (tokens.get(index + 1), tokens.get(index + 2)) {
        (Some(Token::Symbol('=')), Some(Token::Text(value))) => Some(value.clone()),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Text(String),
    Symbol(char),
    Open,
    Close,
}

fn tokens(body: &str) -> Vec<Token> {
    let mut found = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '(' => found.push(Token::Open),
            ')' => found.push(Token::Close),
            '"' => {
                let mut text = String::new();
                loop {
                    match chars.next() {
                        None | Some('"') => break,
                        Some(next) => text.push(next),
                    }
                }
                found.push(Token::Text(text));
            }
            c if c.is_whitespace() => {}
            c if matches!(c, '=' | ',' | '!' | '|' | '&' | '.') => found.push(Token::Symbol(c)),
            c => {
                let mut word = c.to_string();
                while let Some(next) = chars.peek() {
                    if next.is_alphanumeric() || *next == '_' {
                        word.push(*next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                found.push(Token::Word(word));
            }
        }
    }
    found
}

/// Whether `start` opens a string literal, and how many hashes its raw form carries.
fn starts_literal(chars: &[char], start: usize) -> bool {
    match chars.get(start) {
        Some('"') => true,
        Some('r') => raw_string_head(chars, start).is_some(),
        _ => false,
    }
}

fn raw_string_head(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'r') || !is_word_start(chars, start) {
        return None;
    }
    let mut hashes = 0usize;
    let mut index = start + 1;
    while chars.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }
    chars.get(index).copied().filter(|ch| *ch == '"')?;
    Some(hashes)
}

fn is_word_start(chars: &[char], start: usize) -> bool {
    !start
        .checked_sub(1)
        .is_some_and(|before| chars[before].is_alphanumeric() || chars[before] == '_')
}

/// The index just past a string literal. `hashes` marks a raw string, whose contents never escape.
fn string_end(chars: &[char], start: usize, hashes: Option<usize>) -> usize {
    let Some(hashes) = hashes else {
        let mut index = start + 1;
        while index < chars.len() && chars[index] != '"' {
            index += if chars[index] == '\\' { 2 } else { 1 };
        }
        return index + 1;
    };
    let mut index = start + 2 + hashes;
    while index < chars.len() {
        if chars[index] == '"'
            && (0..hashes).all(|offset| chars.get(index + 1 + offset) == Some(&'#'))
        {
            return index + 1 + hashes;
        }
        index += 1;
    }
    index
}

/// The index past a char literal. A newline ends the search, because a lifetime tick is not a character
/// and the scanner must not swallow the rest of the file looking for a quote that never comes.
fn char_end(chars: &[char], start: usize) -> usize {
    let mut index = start + 1;
    while index < chars.len() && chars[index] != '\n' {
        match chars[index] {
            '\'' => return index + 1,
            '\\' => index += 2,
            _ => index += 1,
        }
    }
    start + 1
}

pub const REDS: &[RedCase] = &[
    RedCase {
        name: "cfg names the windows target",
        plant: plant_windows,
    },
    RedCase {
        name: "cfg names the windows target family",
        plant: plant_family,
    },
    RedCase {
        name: "cfg carries a bare windows predicate",
        plant: plant_bare,
    },
    RedCase {
        name: "cfg gates code out of the only supported target",
        plant: plant_not_unix,
    },
    RedCase {
        name: "a crate tree sits outside the closed scan list",
        plant: plant_unlisted_tree,
    },
];

fn source(path: &str, content: &str) -> crate::snapshot::SourceFile {
    crate::snapshot::SourceFile {
        path: path.to_string(),
        content: content.to_string(),
    }
}

fn plant_windows(snap: &mut Snapshot) {
    snap.sources.push(source(
        "xtask/src/windows_probe.rs",
        concat!(
            "pub fn open(path: &str) -> bool {\n",
            "    #[cfg(target_os = \"windows\")]\n",
            "    { !path.is_empty() }\n",
            "    #[cfg(not(target_os = \"windows\"))]\n",
            "    { false }\n",
            "}\n"
        ),
    ));
}

fn plant_family(snap: &mut Snapshot) {
    snap.sources.push(source(
        "xtask/src/family_probe.rs",
        concat!(
            "pub fn separator() -> char {\n",
            "    #[cfg(target_family = \"windows\")]\n",
            "    { '\\\\' }\n",
            "    #[cfg(target_family = \"unix\")]\n",
            "    { '/' }\n",
            "}\n"
        ),
    ));
}

fn plant_bare(snap: &mut Snapshot) {
    snap.sources.push(source(
        "xtask/src/bare_probe.rs",
        "#[cfg(windows)]\npub fn drive_letter() -> char { 'C' }\n",
    ));
}

fn plant_not_unix(snap: &mut Snapshot) {
    snap.sources.push(source(
        "xtask/src/not_unix_probe.rs",
        "#[cfg(not(unix))]\npub fn lock() -> bool { true }\n",
    ));
}

fn plant_unlisted_tree(snap: &mut Snapshot) {
    snap.repo_files
        .push("ghost-runtime/src/not_scanned.rs".to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn findings(code: &str) -> Vec<(usize, String)> {
        branch_findings(code)
    }

    fn one_clean_source(snap: &mut Snapshot) {
        snap.sources.push(source(
            "protocol/src/clean.rs",
            "//! A tree with no platform branch.\n\npub fn value() -> u8 {\n    1\n}\n",
        ));
    }

    #[test]
    fn a_clean_snapshot_reports_nothing() {
        let mut snap = Snapshot::probe();
        snap.sources.clear();
        one_clean_source(&mut snap);
        assert_eq!(check(&snap), Vec::<String>::new(), "{:?}", check(&snap));
    }

    #[test]
    fn a_snapshot_of_no_source_is_a_blind_spot_not_a_pass() {
        let mut snap = Snapshot::probe();
        snap.sources.clear();
        assert_eq!(
            check(&snap),
            vec!["law #1 read no Rust source, so no platform branch was checked"]
        );
    }

    #[test]
    fn the_target_this_repository_builds_is_not_a_branch() {
        for code in [
            "#[cfg(target_os = \"linux\")]\npub fn a() {}\n",
            "#[cfg(unix)]\npub fn b() {}\n",
            "#[cfg(all(unix, target_family = \"unix\"))]\npub fn c() {}\n",
            "#[cfg(test)]\npub fn d() {}\n",
            "#[derive(Debug, Clone)]\npub struct E;\n",
            "#[cfg(feature = \"desktop\")]\npub fn f() {}\n",
        ] {
            assert_eq!(
                findings(code),
                Vec::<(usize, String)>::new(),
                "clean code: {code}"
            );
        }
    }

    #[test]
    fn prose_and_literals_naming_another_target_are_not_a_branch() {
        let code = concat!(
            "//! The repository is Linux-only, so `#[cfg(target_os = \"windows\")]` never appears.\n",
            "/// A note about `cfg(windows)` and `target_family = \"macos\"`.\n",
            "pub const NOTE: &str = \"#[cfg(target_os = \\\"macos\\\")] is refused\";\n",
            "pub fn r() -> &'static str {\n    r#\"#[cfg(windows)]\"#\n}\n",
            "pub fn raw() -> &'static str {\n    r\"#[cfg(windows)]\"\n}\n",
        );
        assert_eq!(findings(code), Vec::<(usize, String)>::new());
    }

    #[test]
    fn a_branch_on_another_target_is_refused_on_the_line_it_sits() {
        let found = findings("#pub fn a() {}\n\n#[cfg(target_os = \"windows\")]\nfn b() {}\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, 3);
        assert_eq!(
            found[0].1,
            "#[cfg] branches on target_os = \"windows\", which is not a target this repository builds for"
        );
    }

    #[test]
    fn a_bare_predicate_names_the_target_it_branches_on() {
        let found = findings("#[cfg(windows)]\nfn a() {}\n");
        assert_eq!(
            found[0].1,
            "#[cfg] branches on windows, which is not a target this repository builds for"
        );
    }

    #[test]
    fn gating_the_supported_target_out_is_a_branch_too() {
        let unix = findings("#[cfg(not(unix))]\nfn a() {}\n");
        let os = findings("#[cfg(not(target_os = \"linux\"))]\nfn b() {}\n");
        assert_eq!(
            unix[0].1,
            "#[cfg(not(…))] gates out unix, which only ever takes one way on a Linux-only tree: the supported target is the one being gated out"
        );
        assert!(
            os[0]
                .1
                .starts_with("#[cfg(not(…))] gates out target_os, which only ever takes one way"),
            "{}",
            os[0].1
        );
    }

    #[test]
    fn one_branch_is_enough_to_be_a_finding_but_a_clean_neighbour_stays_quiet() {
        let found = findings(
            "#[cfg(all(unix, not(target_os = \"macos\")))]\nfn a() {}\n\n#[cfg(target_os = \"linux\")]\nfn b() {}\n",
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, 1);
    }

    #[test]
    fn a_cfg_nested_in_cfg_attr_is_still_read() {
        let found = findings("#[cfg_attr(target_os = \"macos\", allow(dead_code))]\nfn a() {}\n");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn an_inner_attribute_is_read_like_an_outer_one() {
        let found =
            findings("#![cfg_attr(target_os = \"ios\", allow(dead_code))]\npub fn a() {}\n");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn a_key_that_carries_no_value_is_still_a_platform_branch() {
        let found = findings("#[cfg(target_os)]\nfn a() {}\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].1.contains("without a value"), "{}", found[0].1);
    }

    #[test]
    fn a_crate_outside_the_closed_list_is_reported() {
        let mut snap = Snapshot::probe();
        one_clean_source(&mut snap);
        plant_unlisted_tree(&mut snap);
        assert_eq!(
            check(&snap),
            vec![
                "ghost-runtime/src holds Rust source and is outside SCAN_TREES, so law #1 never reads it"
            ]
        );
    }

    #[test]
    fn the_rust_lane_exclusions_are_not_crate_trees() {
        let mut snap = Snapshot::probe();
        for path in [
            "mcp/media/src/main.rs",
            "skills/pack/tool.rs",
            "bench/grade/src/main.rs",
            "desktop/src/App.rs",
            "protocol/tests/wire.rs",
            "xtask/build.rs",
            "desktop/src-tauri/build.rs",
            "desktop/src-tauri/src/main.rs",
        ] {
            snap.repo_files.push(path.to_string());
        }
        assert_eq!(
            trees_on_disk(&snap),
            vec!["desktop/src-tauri/src".to_string(), "xtask/src".to_string()]
        );
    }

    #[test]
    fn every_red_case_reaches_the_real_check() {
        for case in REDS {
            let mut snap = Snapshot::probe();
            one_clean_source(&mut snap);
            (case.plant)(&mut snap);
            let found = check(&snap);
            assert!(
                !found.is_empty(),
                "red case `{}` planted nothing the check reads",
                case.name
            );
        }
    }
}
