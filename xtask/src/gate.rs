//! The verdict contract: which checks run, how each reports, and the literal `GATE:` lines.

use crate::laws;
use crate::secrets;
use crate::snapshot::{self, Snapshot, SourceFile};
use std::path::Path;
use std::process::{Command, ExitCode, Output};

pub struct Check {
    pub name: String,
    pub detail: String,
    pub state: State,
}

pub enum State {
    Pass,
    Fail,
    Skip,
}

impl Check {
    fn pass(name: &str, detail: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            detail: detail.into(),
            state: State::Pass,
        }
    }

    fn fail(name: &str, detail: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            detail: detail.into(),
            state: State::Fail,
        }
    }

    fn skip(name: &str, reason: &str) -> Self {
        Self {
            name: name.to_string(),
            detail: reason.to_string(),
            state: State::Skip,
        }
    }

    fn label(&self) -> String {
        match self.state {
            State::Pass => "PASS",
            State::Fail => "FAIL",
            State::Skip => "SKIP",
        }
        .to_string()
    }
}

/// The three verdict lines, exactly as CI greps them.
pub fn verdict_line(failed: usize, passed: usize, skipped: usize) -> String {
    if failed > 0 {
        format!("GATE: FAIL ({failed} check(s) failed, {passed} pass, {skipped} skip)")
    } else {
        format!("GATE: PASS ({passed} pass, {skipped} skip)")
    }
}

pub fn exit_code_for(failed: usize, pre_init: bool) -> ExitCode {
    if pre_init {
        return ExitCode::from(2);
    }
    if failed > 0 {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Check names are `law-<n>-<slug>` so gate output and the law table in `AGENTS.md` line up.
pub fn law_check_name(law: &laws::Law) -> String {
    let rest = law.name.strip_prefix("law #").unwrap_or(law.name);
    let slug: String = rest
        .chars()
        .map(|ch| if ch.is_whitespace() { '-' } else { ch })
        .collect();
    format!("law-{slug}")
}

pub fn run_checks(snap: &Snapshot) -> Vec<Check> {
    let mut checks = vec![
        toolchain_check(),
        snapshot_check(snap),
        cargo_check(
            "rust-format",
            &["fmt", "--all", "--", "--check"],
            "formatting differs from rustfmt",
        ),
        cargo_check(
            "rust-clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
            "clippy reported warnings or errors",
        ),
        test_check(snap),
        protocol_leaf_check(snap),
        red_proof_check(
            "protocol-leaf-red-proof",
            protocol_leaf_findings,
            PROTOCOL_LEAF_REDS,
        ),
        desktop_build_check(snap),
        red_proof_check(
            "desktop-build-red-proof",
            desktop_build_findings,
            DESKTOP_BUILD_REDS,
        ),
        mirror_check(snap),
        red_proof_check(
            "wire-mirror-red-proof",
            crate::tstypes::mirror_findings,
            crate::tstypes::MIRROR_REDS,
        ),
    ];
    // Each check runs twice on purpose: once over the real repo, once over snapshots whose only
    // difference is a planted error, so a check that can never fail cannot report PASS.
    for law in laws::LAWS {
        push_pair(
            &mut checks,
            &law_check_name(law),
            law.owner_row,
            snap,
            law.check,
            law.reds,
        );
    }
    for scan in secrets::SCANS {
        push_pair(
            &mut checks,
            scan.name,
            scan.owner_row,
            snap,
            scan.check,
            scan.reds,
        );
    }
    checks
}

fn push_pair(
    checks: &mut Vec<Check>,
    name: &str,
    owner_row: &str,
    snap: &Snapshot,
    run: laws::Check,
    reds: &'static [laws::RedCase],
) {
    let effective = laws::row_status(owner_row, snap);
    if effective == "OK" {
        let findings = run(snap);
        if findings.is_empty() {
            checks.push(Check::pass(name, "0 findings"));
        } else {
            checks.push(Check::fail(name, findings.join("; ")));
        }
    } else {
        checks.push(Check::skip(name, &effective));
    }
    let proof = format!("{name}-red-proof");
    checks.push(red_proof_check(&proof, run, reds));
}

pub fn run_and_report() -> ExitCode {
    let snap = snapshot::collect(Path::new("."));
    if !snap.has_commit {
        println!("GATE: SKIP (pre-init)");
        return ExitCode::from(2);
    }
    let checks = run_checks(&snap);
    let mut passed = 0;
    let mut failed = 0;
    let mut skipped = 0;
    for check in &checks {
        match check.state {
            State::Pass => passed += 1,
            State::Fail => failed += 1,
            State::Skip => skipped += 1,
        }
        println!("{} {} ({})", check.label(), check.name, check.detail);
    }
    println!("{}", verdict_line(failed, passed, skipped));
    exit_code_for(failed, false)
}

/// A law reading zero files reports no findings, so an empty snapshot must never let the gate
/// report PASS.
fn snapshot_check(snap: &Snapshot) -> Check {
    let name = "snapshot";
    if !snap.gather_errors.is_empty() {
        return Check::fail(name, snap.gather_errors.join("; "));
    }
    if snap.repo_files.is_empty() {
        return Check::fail(name, "gathered no files from the working tree");
    }
    if snap.sources.is_empty() {
        return Check::fail(name, "gathered no Rust source from the scan set");
    }
    Check::pass(
        name,
        format!(
            "{} files, {} Rust sources, {} tracked, {} not scannable as text, {} dependencies",
            snap.repo_files.len(),
            snap.sources.len(),
            snap.tracked.len(),
            snap.unscanned.len(),
            snap.dependencies.len()
        ),
    )
}

fn toolchain_check() -> Check {
    let name = "toolchain-rust-1.88";
    let Ok(output) = Command::new("rustc").arg("--version").output() else {
        return Check::skip(name, "rustc not on PATH");
    };
    if !output.status.success() {
        return Check::fail(name, "rustc --version failed");
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let Some(version) = text.split_whitespace().find(|word| word.starts_with("1.")) else {
        return Check::fail(name, format!("version not parseable from {text:?}"));
    };
    let minor: u32 = version
        .split('.')
        .nth(1)
        .and_then(|part| part.split(['-', '+']).next())
        .and_then(|part| part.parse().ok())
        .unwrap_or(0);
    if minor < 88 {
        Check::fail(
            name,
            format!("rustc {version} is older than the pinned 1.88"),
        )
    } else {
        Check::pass(name, format!("rustc {version}"))
    }
}

fn cargo_check(name: &str, args: &[&str], failure_detail: &str) -> Check {
    match Command::new("cargo").args(args).output() {
        Ok(output) if output.status.success() => Check::pass(name, stdout_tail(&output)),
        Ok(output) => {
            let mut detail = failure_detail.to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            if !stderr.trim().is_empty() {
                detail.push_str(": ");
                detail.push_str(&stderr_tail(&stderr));
            }
            Check::fail(name, detail)
        }
        Err(error) => Check::fail(name, format!("{name} unavailable: {error}")),
    }
}

/// The gate declares the test count itself, straight from the sources it scans, and refuses to
/// report PASS unless the harness ran exactly that many tests with nothing ignored or filtered.
fn test_check(snap: &Snapshot) -> Check {
    let name = "rust-tests";
    let declared = laws::count_tests_in(&snap.sources);
    if declared == 0 {
        return Check::fail(name, "no #[test] found in the scanned trees");
    }
    let Ok(output) = Command::new("cargo")
        .args(["test", "--workspace", "--locked"])
        .output()
    else {
        return Check::fail(name, "cargo test unavailable");
    };
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let Some(tally) = tally_of(&combined) else {
        return Check::fail(name, "cargo test printed no test result summary");
    };
    if !output.status.success() || tally.failed > 0 {
        return Check::fail(
            name,
            format!("{} test(s) failed, {} passed", tally.failed, tally.passed),
        );
    }
    if tally.passed != declared {
        return Check::fail(
            name,
            format!(
                "declared {declared} tests, harness reported {} passed",
                tally.passed
            ),
        );
    }
    if tally.ignored > 0 || tally.filtered > 0 {
        return Check::fail(
            name,
            format!(
                "{} ignored and {} filtered tests: the gate counts what it runs",
                tally.ignored, tally.filtered
            ),
        );
    }
    Check::pass(name, format!("{declared} tests, 0 ignored, 0 skipped"))
}

/// Sums the `test result: ok. N passed; N failed; N ignored; N filtered out` lines the harness prints.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    passed: usize,
    failed: usize,
    ignored: usize,
    filtered: usize,
}

fn tally_of(output: &str) -> Option<Tally> {
    let mut total = Tally::default();
    let mut saw_summary = false;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("test result:") else {
            continue;
        };
        saw_summary = true;
        let words: Vec<&str> = rest.split_whitespace().collect();
        for pair in words.windows(2) {
            let Ok(count) = pair[0].parse::<usize>() else {
                continue;
            };
            match pair[1].trim_end_matches(';') {
                "passed" => total.passed += count,
                "failed" => total.failed += count,
                "ignored" => total.ignored += count,
                "filtered" => total.filtered += count,
                _ => {}
            }
        }
    }
    if saw_summary { Some(total) } else { None }
}

/// The layout table in `docs/SPEC.md` §2 keeps `protocol` a pure leaf, and `AGENTS.md` says it is
/// checked per-crate so workspace feature unification cannot pull `rusqlite`, `rustls`, `rayon` or
/// `notify` into its tree. Both halves run: the crate must build alone, and its own manifest must
/// still declare only the serde pair.
fn protocol_leaf_check(snap: &Snapshot) -> Check {
    let name = "protocol-leaf";
    let build = cargo_check(
        name,
        &["check", "-p", "protocol", "--locked"],
        "protocol does not build on its own",
    );
    if !matches!(build.state, State::Pass) {
        return build;
    }
    let findings = protocol_leaf_findings(snap);
    if findings.is_empty() {
        return Check::pass(name, "builds alone; serde and serde_json are its only deps");
    }
    Check::fail(name, findings.join("; "))
}

/// The renderer imports a generated mirror of the wire types instead of hand-written declarations.
/// This line re-runs the generator over the sources in the snapshot and compares, so a committed
/// `desktop/src/protocol.ts` that no longer matches the crate is red before anyone opens the app.
fn mirror_check(snap: &Snapshot) -> Check {
    let name = "wire-mirror";
    let findings = crate::tstypes::mirror_findings(snap);
    if findings.is_empty() {
        return Check::pass(
            name,
            format!("{} matches protocol", crate::tstypes::OUTPUT_PATH),
        );
    }
    Check::fail(name, findings.join("; "))
}

fn protocol_leaf_findings(snap: &Snapshot) -> Vec<String> {
    let Some(manifest) = snap
        .tracked
        .iter()
        .find(|file| file.path == "protocol/Cargo.toml")
    else {
        // No manifest in this snapshot: the per-crate build above is what reports a missing crate.
        return Vec::new();
    };
    declared_dependencies(&manifest.content)
        .into_iter()
        .filter(|name| !PROTOCOL_LEAF_DEPS.contains(&name.as_str()))
        .map(|name| {
            format!(
                "protocol depends on `{name}`; the leaf crate speaks only {}",
                PROTOCOL_LEAF_DEPS.join(" and ")
            )
        })
        .collect()
}

const PROTOCOL_LEAF_DEPS: &[&str] = &["serde", "serde_json"];

const PROTOCOL_LEAF_REDS: &[laws::RedCase] = &[
    laws::RedCase {
        name: "heavy dependency declared in the leaf manifest",
        plant: plant_heavy_leaf_dep,
    },
    laws::RedCase {
        name: "dependency hidden under a nested table",
        plant: plant_dependency_table_outside_the_manifest,
    },
];

/// Keys under any table that declares what the crate needs at run time: `[dependencies]`,
/// `[package.dependencies]` and the `[target.<cfg>.dependencies]` form. Dev and build tables are
/// skipped — they never enter a dependent's tree.
fn declared_dependencies(content: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = is_dependency_table(trimmed);
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once('=') {
            names.push(key.trim().to_string());
        }
    }
    names
}
fn is_dependency_table(header: &str) -> bool {
    let Some(inner) = header.strip_prefix('[').and_then(|h| h.strip_suffix(']')) else {
        return false;
    };
    let inner = inner.trim();
    inner == "dependencies" || inner.ends_with(".dependencies")
}

fn plant_heavy_leaf_dep(snap: &mut Snapshot) {
    snap.tracked.push(SourceFile {
        path: "protocol/Cargo.toml".to_string(),
        content: "[dependencies]\nserde = \"1.0\"\nrusqlite = { version = \"0.37\", features = [\"bundled\"] }\n"
            .to_string(),
    });
}

fn plant_dependency_table_outside_the_manifest(snap: &mut Snapshot) {
    snap.tracked.push(SourceFile {
        path: "protocol/Cargo.toml".to_string(),
        content: "[package]\nname = \"protocol\"\n\n[package.dependencies]\nrustls = \"0.23\"\n"
            .to_string(),
    });
}

const DESKTOP_MANIFEST: &str = "desktop/package.json";

/// The renderer's own build line: typecheck plus production bundle, run the way a developer runs it.
/// Node is a prerequisite of this line only — the gate never installs it, and a machine without npm
/// is told so out loud.
fn desktop_build_check(snap: &Snapshot) -> Check {
    let name = "desktop-build";
    if !snap
        .tracked
        .iter()
        .any(|file| file.path == DESKTOP_MANIFEST)
    {
        return Check::fail(name, format!("{DESKTOP_MANIFEST} is not tracked"));
    }
    let Ok(output) = Command::new("npm")
        .args(["--prefix", "desktop", "run", "build"])
        .output()
    else {
        return Check::skip(name, "npm not on PATH");
    };
    if !output.status.success() {
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Check::fail(
            name,
            format!("desktop build failed: {}", stderr_tail(&combined)),
        );
    }
    match largest_asset() {
        Some((path, bytes)) => Check::pass(
            name,
            format!("built, largest asset {path} at {}", kibibytes(bytes)),
        ),
        None => Check::fail(name, "build succeeded but wrote no desktop/dist asset"),
    }
}

/// The bundle report: the biggest file the production build emitted.
fn largest_asset() -> Option<(String, u64)> {
    let desktop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../desktop");
    let mut best: Option<(String, u64)> = None;
    let mut stack = vec![desktop.join("dist")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let relative = path
                .strip_prefix(&desktop)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            if best.as_ref().is_none_or(|(_, size)| meta.len() > *size) {
                best = Some((relative, meta.len()));
            }
        }
    }
    best
}

fn kibibytes(bytes: u64) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

/// What the build line is wired to. A manifest whose `build` script stops typechecking turns the
/// `desktop-build` line into a bundler that ships type errors, so the wiring is checked too.
fn desktop_build_findings(snap: &Snapshot) -> Vec<String> {
    let Some(manifest) = snap
        .tracked
        .iter()
        .find(|file| file.path == DESKTOP_MANIFEST)
    else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&manifest.content) else {
        return vec![format!("{DESKTOP_MANIFEST} is not valid JSON")];
    };
    let mut findings = Vec::new();
    let build = value
        .get("scripts")
        .and_then(|scripts| scripts.get("build"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if !build.contains("tsc --noEmit") {
        findings.push(format!(
            "{DESKTOP_MANIFEST} scripts.build does not typecheck the renderer"
        ));
    }
    if !build.contains("vite build") {
        findings.push(format!(
            "{DESKTOP_MANIFEST} scripts.build does not produce a bundle"
        ));
    }
    for (table, name) in [
        ("dependencies", "react"),
        ("devDependencies", "tailwindcss"),
        ("devDependencies", "@tailwindcss/vite"),
    ] {
        if !value
            .get(table)
            .is_some_and(|deps| deps.get(name).is_some())
        {
            findings.push(format!("{DESKTOP_MANIFEST} {table} is missing `{name}`"));
        }
    }
    findings
}

const DESKTOP_BUILD_REDS: &[laws::RedCase] = &[
    laws::RedCase {
        name: "build script that bundles without typechecking",
        plant: plant_build_without_typecheck,
    },
    laws::RedCase {
        name: "manifest without the theme plugin",
        plant: plant_manifest_without_theme_plugin,
    },
];

fn plant_build_without_typecheck(snap: &mut Snapshot) {
    snap.tracked.push(desktop_manifest(
        r#"{"dependencies":{"react":"19"},"devDependencies":{"tailwindcss":"4","@tailwindcss/vite":"4"},"scripts":{"build":"vite build"}}"#,
    ));
}

fn plant_manifest_without_theme_plugin(snap: &mut Snapshot) {
    snap.tracked.push(desktop_manifest(
        r#"{"dependencies":{"react":"19"},"devDependencies":{"tailwindcss":"4"},"scripts":{"build":"tsc --noEmit && vite build"}}"#,
    ));
}

fn desktop_manifest(content: &str) -> SourceFile {
    SourceFile {
        path: DESKTOP_MANIFEST.to_string(),
        content: content.to_string(),
    }
}

/// A check that can never fail is not a check: the clean probe must pass and every planted error
/// must produce a finding.
fn red_proof_check(name: &str, run: laws::Check, reds: &'static [laws::RedCase]) -> Check {
    let mut problems: Vec<String> = Vec::new();
    let clean = run(&Snapshot::probe());
    if !clean.is_empty() {
        problems.push(format!(
            "clean snapshot does not pass: {}",
            clean.join("; ")
        ));
    }
    for case in reds {
        let mut planted = Snapshot::probe();
        (case.plant)(&mut planted);
        if run(&planted).is_empty() {
            problems.push(format!("planted {} produced no finding", case.name));
        }
    }
    if problems.is_empty() {
        Check::pass(name, format!("{} red case(s) caught", reds.len()))
    } else {
        Check::fail(name, problems.join("; "))
    }
}

fn stdout_tail(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let source = if text.trim().is_empty() {
        &stderr
    } else {
        &text
    };
    let line = source
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    if line.is_empty() {
        return "clean".to_string();
    }
    truncate(line, 80)
}

fn stderr_tail(stderr: &str) -> String {
    truncate(
        stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("")
            .trim(),
        120,
    )
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    text.chars().take(width).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        DESKTOP_BUILD_REDS, State, Tally, declared_dependencies, desktop_build_findings,
        law_check_name, protocol_leaf_findings, red_proof_check, snapshot_check, tally_of,
        verdict_line,
    };
    use crate::laws::LAWS;
    use crate::snapshot::{Snapshot, SourceFile};
    use std::process::ExitCode;

    fn manifest(content: &str) -> Snapshot {
        let mut snap = Snapshot::probe();
        snap.tracked.push(SourceFile {
            path: "protocol/Cargo.toml".to_string(),
            content: content.to_string(),
        });
        snap
    }

    #[test]
    fn the_leaf_crate_passes_with_the_serde_pair_only() {
        let snap = manifest(
            "[package]\nname = \"protocol\"\n\n[dependencies]\nserde = { version = \"1.0\", features = [\"derive\"] }\nserde_json = \"1.0\"\n",
        );
        assert!(
            protocol_leaf_findings(&snap).is_empty(),
            "the declared leaf deps were reported: {:?}",
            protocol_leaf_findings(&snap)
        );
    }

    #[test]
    fn a_heavy_dependency_in_the_leaf_manifest_is_named() {
        let snap = manifest("[dependencies]\nserde = \"1.0\"\nrusqlite = \"0.37\"\n");
        let findings = protocol_leaf_findings(&snap);
        assert_eq!(findings.len(), 1, "expected one finding, got {findings:?}");
        assert!(
            findings[0].contains("rusqlite"),
            "the offending crate is not named: {findings:?}"
        );
    }

    #[test]
    fn dependencies_declared_outside_the_plain_table_are_still_read() {
        let snap = manifest(
            "[package]\nname = \"protocol\"\n\n[package.dependencies]\nrustls = \"0.23\"\n",
        );
        assert!(
            !protocol_leaf_findings(&snap).is_empty(),
            "a dep hidden under [package.dependencies] slipped through"
        );
        assert_eq!(
            declared_dependencies("[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n"),
            vec!["libc".to_string()],
            "the target table was not read as a dependency table"
        );
    }

    #[test]
    fn dev_and_build_tables_are_not_run_time_dependencies() {
        assert!(
            declared_dependencies(
                "[dev-dependencies]\ncriterion = \"0.5\"\n[build-dependencies]\ncc = \"1\"\n"
            )
            .is_empty()
        );
        assert_eq!(
            declared_dependencies(
                "[dependencies]\nserde = \"1\"\n\n[dev-dependencies]\nkid = \"1\"\n"
            ),
            vec!["serde".to_string()]
        );
    }

    #[test]
    fn a_snapshot_that_read_nothing_cannot_pass() {
        assert!(matches!(
            snapshot_check(&Snapshot::default()).state,
            State::Fail
        ));
        let gathered = Snapshot {
            has_commit: true,
            repo_files: vec!["xtask/src/main.rs".to_string()],
            sources: vec![SourceFile {
                path: "xtask/src/main.rs".to_string(),
                content: "fn main() {}\n".to_string(),
            }],
            ..Snapshot::default()
        };
        assert!(matches!(snapshot_check(&gathered).state, State::Pass));
    }

    #[test]
    fn files_that_are_not_text_show_up_in_the_snapshot_line() {
        let gathered = Snapshot {
            has_commit: true,
            repo_files: vec![
                "xtask/src/main.rs".to_string(),
                "assets/logo.png".to_string(),
            ],
            sources: vec![SourceFile {
                path: "xtask/src/main.rs".to_string(),
                content: "fn main() {}\n".to_string(),
            }],
            unscanned: vec!["assets/logo.png".to_string()],
            ..Snapshot::default()
        };
        let check = snapshot_check(&gathered);
        assert!(matches!(check.state, State::Pass));
        assert!(
            check.detail.contains("1 not scannable as text"),
            "binary files are hidden: {}",
            check.detail
        );
    }

    #[test]
    fn verdict_tokens_match_the_contract() {
        assert_eq!(verdict_line(0, 6, 0), "GATE: PASS (6 pass, 0 skip)");
        assert_eq!(verdict_line(0, 2, 9), "GATE: PASS (2 pass, 9 skip)");
        assert_eq!(
            verdict_line(1, 2, 9),
            "GATE: FAIL (1 check(s) failed, 2 pass, 9 skip)"
        );
    }

    #[test]
    fn exit_codes_follow_the_verdict() {
        assert_eq!(super::exit_code_for(0, false), ExitCode::SUCCESS);
        assert_eq!(super::exit_code_for(1, false), ExitCode::FAILURE);
        assert_eq!(super::exit_code_for(0, true), ExitCode::from(2));
    }

    #[test]
    fn harness_summary_is_summed_over_every_target() {
        let output = concat!(
            "test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
            "test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n",
        );
        assert_eq!(
            tally_of(output),
            Some(Tally {
                passed: 23,
                failed: 0,
                ignored: 0,
                filtered: 0
            })
        );
        assert_eq!(tally_of("no harness here"), None);
    }

    #[test]
    fn law_check_names_follow_the_slug_contract() {
        let names: Vec<String> = LAWS.iter().map(law_check_name).collect();
        assert_eq!(
            names,
            vec![
                "law-4-python-free",
                "law-5-registry-shape",
                "law-8-panic-ratchet",
                "law-14-dependency-licences",
                "law-13-handoff-is-wire-data",
                "law-12-palette-pin",
                "law-1-platform-adapters",
                "law-10-manifest-floors",
            ]
        );
    }

    #[test]
    fn the_frontend_pairs_catch_their_own_planted_errors() {
        let palette = LAWS
            .iter()
            .find(|law| law.name == "law #12 palette pin")
            .expect("law #12 must be in the table to be provable");
        for check in [
            red_proof_check("law-12-palette-pin-red-proof", palette.check, palette.reds),
            red_proof_check(
                "desktop-build-red-proof",
                desktop_build_findings,
                DESKTOP_BUILD_REDS,
            ),
            red_proof_check(
                "wire-mirror-red-proof",
                crate::tstypes::mirror_findings,
                crate::tstypes::MIRROR_REDS,
            ),
        ] {
            assert!(
                matches!(check.state, State::Pass),
                "{} reported {}",
                check.name,
                check.detail
            );
        }
    }
}
