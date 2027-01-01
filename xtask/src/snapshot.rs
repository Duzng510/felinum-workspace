//! Snapshot collection.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::laws::{counted_tree, scanned_tree};

pub const REGISTRY_PATH: &str = "docs/TASKS.md";

const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", "dist", "crashes"];

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct Dependency {
    pub name: String,
    pub version: String,
    pub licence: String,
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub has_commit: bool,
    pub registry_text: Option<String>,
    pub repo_files: Vec<String>,
    pub sources: Vec<SourceFile>,
    pub tracked: Vec<SourceFile>,
    pub unscanned: Vec<String>,
    pub dependencies: Vec<Dependency>,
    pub gather_errors: Vec<String>,
}

impl Snapshot {
    /// Baseline used by the law red cases: every input present and clean, so a planted error is the
    /// only thing a law can react to.
    pub fn probe() -> Self {
        Self {
            has_commit: true,
            registry_text: Some(
                "| ID | Task | Status | Notes/PR |\n|---|---|---|---|\n| T002 | gate | DONE | PR #2 |\n"
                    .to_string(),
            ),
            repo_files: vec!["xtask/src/main.rs".to_string()],
            sources: Vec::new(),
            tracked: vec![SourceFile {
                path: "README.md".to_string(),
                content: "# felinum-workspace\n\nA sidecar and its desktop.\n".to_string(),
            }],
            unscanned: Vec::new(),
            dependencies: Vec::new(),
            gather_errors: Vec::new(),
        }
    }
}

pub fn collect(root: &Path) -> Snapshot {
    let has_commit = git_has_commit(root);
    if !has_commit {
        return Snapshot::default();
    }
    let mut snap = Snapshot {
        has_commit: true,
        ..Snapshot::default()
    };

    snap.registry_text = fs::read_to_string(root.join(REGISTRY_PATH)).ok();

    let mut files = Vec::new();
    walk_files(root, root, &mut files);
    files.sort();
    snap.repo_files = files;

    for path in &snap.repo_files {
        if !path.ends_with(".rs") || !(scanned_tree(path) || counted_tree(path)) {
            continue;
        }
        let content = match fs::read_to_string(root.join(path)) {
            Ok(content) => content,
            Err(why) => {
                snap.gather_errors
                    .push(format!("{path}: unreadable source ({why})"));
                continue;
            }
        };
        snap.sources.push(SourceFile {
            path: path.clone(),
            content,
        });
    }

    let mut deps = Vec::new();
    collect_dependencies(root, &mut deps, &mut snap.gather_errors);
    deps.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    snap.dependencies = deps;

    let mut tracked = Vec::new();
    collect_tracked(
        root,
        &mut tracked,
        &mut snap.unscanned,
        &mut snap.gather_errors,
    );
    tracked.sort_by(|a, b| a.path.cmp(&b.path));
    snap.tracked = tracked;

    snap
}

fn collect_tracked(
    root: &Path,
    out: &mut Vec<SourceFile>,
    unscanned: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    let workdir = root.display().to_string();
    let output = match Command::new("git")
        .args(["-C", &workdir, "ls-files", "-z"])
        .output()
    {
        Ok(output) => output,
        Err(why) => {
            errors.push(format!("git ls-files could not run ({why})"));
            return;
        }
    };
    if !output.status.success() {
        errors.push("git ls-files reported a failure".to_string());
        return;
    }
    for entry in String::from_utf8_lossy(&output.stdout).split('\0') {
        if entry.is_empty() {
            continue;
        }
        match fs::read_to_string(root.join(entry)) {
            Ok(content) => out.push(SourceFile {
                path: entry.to_string(),
                content,
            }),
            Err(why) if why.kind() == std::io::ErrorKind::InvalidData => {
                unscanned.push(entry.to_string());
            }
            Err(why) => errors.push(format!("{entry}: tracked file unreadable ({why})")),
        }
    }
}

fn git_has_commit(root: &Path) -> bool {
    Command::new("git")
        .args(["-C", &root.display().to_string(), "rev-parse", "HEAD"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk_files(root, &path, out);
        } else if let Some(relative) = relative_path(root, &path) {
            out.push(relative);
        }
    }
}

fn relative_path(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|rest| rest.to_string_lossy().replace('\\', "/"))
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    #[serde(default)]
    workspace_members: Vec<String>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    #[serde(default)]
    license: Option<String>,
    id: String,
}

fn collect_dependencies(root: &Path, out: &mut Vec<Dependency>, errors: &mut Vec<String>) {
    let workdir = root.display().to_string();
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(&workdir)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(why) => {
            errors.push(format!("cargo metadata could not run ({why})"));
            return;
        }
    };
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        errors.push(format!("cargo metadata --locked failed: {text}"));
        return;
    }
    let parsed: Metadata = match serde_json::from_slice(&output.stdout) {
        Ok(parsed) => parsed,
        Err(why) => {
            errors.push(format!("cargo metadata output unreadable ({why})"));
            return;
        }
    };
    for package in parsed.packages {
        if parsed.workspace_members.contains(&package.id) {
            continue;
        }
        out.push(Dependency {
            name: package.name,
            version: package.version,
            licence: package.license.unwrap_or_default(),
        });
    }
}
