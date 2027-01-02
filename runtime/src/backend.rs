//! Where a driver binary lives, and the command that puts it into protocol mode.
//!
//! The sidecar starts a program the operator already has, so this module only answers two questions: which
//! command a known driver name means, and whether that program is actually reachable from here. It never
//! installs anything, never reads a credential of another tool, and never guesses at a layout it was not
//! told about — a binary that is not on the path is a stated miss, and an explicit path the operator
//! supplies is the way to reach one that lives elsewhere.

use std::fmt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The drivers this build speaks, each with the argv that starts it in protocol mode. A driver joins the
/// list with its own row; an unknown name is refused rather than tried.
pub const DRIVERS: &[(&str, &[&str])] = &[("opencode", &["opencode", "acp"])];

/// A backend the sidecar can start: the driver it was asked for, the program it resolved to, and the argv
/// that speaks the protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backend {
    pub driver: String,
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl Backend {
    /// The argv the child is started with, program first.
    pub fn argv(&self) -> Vec<String> {
        let mut argv = vec![self.program.to_string_lossy().to_string()];
        argv.extend(self.args.iter().cloned());
        argv
    }
}

/// Why a backend could not be started. Each arm says which name was looked for, because the operator's next
/// act is a path or an install and both need to know what the sidecar could not find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// No driver of this build carries that name.
    UnknownDriver { driver: String },
    /// The name was searched for in every entry of the search path and no runnable file answered.
    NotFound { program: String },
    /// A file answered under that name but cannot be executed.
    NotExecutable { path: PathBuf },
    /// A path the operator named is not a file.
    UnusablePath { path: PathBuf },
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDriver { driver } => write!(
                f,
                "no driver in this build is named {driver}; known drivers: {}",
                DRIVERS
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<&str>>()
                    .join(", "),
            ),
            Self::NotFound { program } => {
                write!(f, "no runnable {program} was found on the search path")
            }
            Self::NotExecutable { path } => {
                write!(f, "{} exists but is not executable", path.display())
            }
            Self::UnusablePath { path } => {
                write!(f, "{} is not a file that can be run", path.display())
            }
        }
    }
}

impl std::error::Error for BackendError {}

/// Resolve `driver` against `path_value`, a `:`-separated search path. `at` overrides the search with a path
/// the operator named, which is how a CLI living outside the search path is reached without the sidecar
/// learning where anyone keeps one.
pub fn find(driver: &str, path_value: &str, at: Option<&Path>) -> Result<Backend, BackendError> {
    let argv = DRIVERS
        .iter()
        .find(|(name, _)| *name == driver)
        .map(|(_, argv)| argv.to_vec())
        .ok_or_else(|| BackendError::UnknownDriver {
            driver: driver.to_string(),
        })?;
    let program = argv.first().copied().unwrap_or_default().to_string();
    let args = argv
        .iter()
        .skip(1)
        .map(|arg| arg.to_string())
        .collect::<Vec<String>>();
    let program = match at {
        Some(explicit) => {
            let path = explicit.to_path_buf();
            let meta = std::fs::metadata(&path)
                .map_err(|_| BackendError::UnusablePath { path: path.clone() })?;
            if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
                return Err(BackendError::UnusablePath { path });
            }
            path
        }
        None => search(&program, path_value)?,
    };
    Ok(Backend {
        driver: driver.to_string(),
        program,
        args,
    })
}

/// Resolve `driver` against the environment this process was started with.
pub fn resolve(driver: &str, at: Option<&Path>) -> Result<Backend, BackendError> {
    let path_value = std::env::var("PATH").unwrap_or_default();
    find(driver, &path_value, at)
}

fn search(program: &str, path_value: &str) -> Result<PathBuf, BackendError> {
    let mut blocked = None;
    for entry in path_value.split(':') {
        if entry.is_empty() {
            continue;
        }
        let candidate = Path::new(entry).join(program);
        let Ok(meta) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta.permissions().mode() & 0o111 == 0 {
            blocked = Some(candidate);
            continue;
        }
        return Ok(candidate);
    }
    match blocked {
        Some(path) => Err(BackendError::NotExecutable { path }),
        None => Err(BackendError::NotFound {
            program: program.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// A scratch directory holding a file named like the driver. Nothing here reads a real machine's
    /// layout: the search path the module walks is the one the test builds.
    fn scratch(tag: &str, mode: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "felinum-backend-{}-{}-{}",
            std::process::id(),
            tag,
            uuid_like(tag)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch dir built");
        if mode != 0 {
            let program = dir.join("opencode");
            fs::write(&program, b"#!/bin/sh\nexit 0\n").expect("program file written");
            fs::set_permissions(&program, fs::Permissions::from_mode(mode))
                .expect("permissions set");
        }
        dir
    }

    fn uuid_like(tag: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (tag, std::thread::current().name()).hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn a_known_driver_is_started_in_protocol_mode() {
        let dir = scratch("launch", 0o755);
        let backend = find("opencode", &dir.to_string_lossy(), None).expect("the driver is found");
        assert_eq!(backend.driver, "opencode");
        assert_eq!(backend.program, dir.join("opencode"));
        assert_eq!(backend.args, vec!["acp".to_string()]);
        assert_eq!(
            backend.argv(),
            vec![
                dir.join("opencode").to_string_lossy().to_string(),
                "acp".to_string(),
            ],
        );
        fs::remove_dir_all(&dir).expect("scratch cleaned");
    }

    #[test]
    fn a_name_this_build_has_no_driver_for_is_refused_by_that_name() {
        let error = resolve("claude", None).expect_err("no driver answers to that name");
        assert_eq!(
            error,
            BackendError::UnknownDriver {
                driver: "claude".to_string(),
            }
        );
        assert_eq!(
            error.to_string(),
            "no driver in this build is named claude; known drivers: opencode"
        );
    }

    #[test]
    fn a_missing_program_says_which_name_was_searched_for() {
        let dir = scratch("absent", 0);
        let error = find("opencode", &dir.to_string_lossy(), None).expect_err("nothing is there");
        assert_eq!(
            error,
            BackendError::NotFound {
                program: "opencode".to_string(),
            }
        );
        fs::remove_dir_all(&dir).expect("scratch cleaned");
    }

    #[test]
    fn a_file_that_cannot_be_executed_is_named_rather_than_reported_missing() {
        let dir = scratch("unrunnable", 0o644);
        let error = find("opencode", &dir.to_string_lossy(), None).expect_err("it is not runnable");
        assert_eq!(
            error,
            BackendError::NotExecutable {
                path: dir.join("opencode"),
            }
        );
        fs::remove_dir_all(&dir).expect("scratch cleaned");
    }

    #[test]
    fn a_directory_under_the_name_is_not_an_answer() {
        let dir = scratch("directory", 0);
        fs::create_dir(dir.join("opencode")).expect("a directory named like the driver");
        let error =
            find("opencode", &dir.to_string_lossy(), None).expect_err("a directory does not run");
        assert_eq!(
            error,
            BackendError::NotFound {
                program: "opencode".to_string(),
            }
        );
        fs::remove_dir_all(&dir).expect("scratch cleaned");
    }

    #[test]
    fn a_later_runnable_entry_is_used_when_an_earlier_one_is_not() {
        let blocked = scratch("blocked", 0o600);
        let good = scratch("good", 0o755);
        let path = format!("::{}:{}", blocked.to_string_lossy(), good.to_string_lossy());
        let backend = find("opencode", &path, None).expect("the second entry answers");
        assert_eq!(backend.program, good.join("opencode"));
        fs::remove_dir_all(&blocked).expect("scratch cleaned");
        fs::remove_dir_all(&good).expect("scratch cleaned");
    }

    #[test]
    fn an_explicit_path_replaces_the_search_and_still_launches_protocol_mode() {
        let elsewhere = scratch("explicit", 0o700);
        let empty = scratch("empty", 0);
        let backend = find(
            "opencode",
            &empty.to_string_lossy(),
            Some(&elsewhere.join("opencode")),
        )
        .expect("the named path is used");
        assert_eq!(backend.program, elsewhere.join("opencode"));
        assert_eq!(backend.args, vec!["acp".to_string()]);
        fs::remove_dir_all(&elsewhere).expect("scratch cleaned");
        fs::remove_dir_all(&empty).expect("scratch cleaned");
    }

    #[test]
    fn an_explicit_path_that_cannot_run_is_refused_before_a_child_is_started() {
        let dir = scratch("bad-path", 0);
        for absent in [dir.join("opencode"), dir.join("nope")] {
            let error = find("opencode", "", Some(&absent)).expect_err("nothing runnable is named");
            assert_eq!(error, BackendError::UnusablePath { path: absent });
        }
        fs::create_dir(dir.join("adir")).expect("a directory is named");
        let error = find("opencode", "", Some(&dir.join("adir")))
            .expect_err("a directory cannot be started");
        assert_eq!(
            error,
            BackendError::UnusablePath {
                path: dir.join("adir"),
            }
        );
        fs::remove_dir_all(&dir).expect("scratch cleaned");
    }
}
