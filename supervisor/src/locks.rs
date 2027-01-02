//! Two locks, each answering one question: is another sidecar already running as this user, and is
//! another sidecar already working in this workspace.
//!
//! Both are `flock` on a file under the state directory, which means the kernel owns the expiry. A
//! sidecar that is killed, crashes or has its machine powered off leaves no lock behind, because the lock
//! lives on the open file description and the kernel closes those when the process dies. That is why
//! neither lock carries a time-to-live: a stale row here would be a claim about another process, and a
//! clock is not evidence about it. The per-file lease is a different object with a different owner — it is
//! a claim that has to survive the sidecar restarting, so it is the one the identity-and-sweep rule covers.
//!
//! The text written into a lock file names the holder. It is a label for whoever reads it afterwards, and
//! nothing in this crate decides a lock from it.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::platform;

/// A held lock. It releases when this value drops, and the file stays on disk: a lock is a claim on a
/// name, not the name itself.
#[derive(Debug)]
pub struct Lock {
    /// Nothing reads the descriptor, and that is the point: the kernel keeps the claim alive while this
    /// file is open and drops it the moment the value is released or the process dies.
    _held: File,
    path: PathBuf,
}

impl Lock {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Why a lock was not taken, in the words a log line prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// Somebody else holds it now. Refusing is the whole point: a sidecar that queued instead would start
    /// a second turn against the same workspace.
    Contended { path: PathBuf },
    /// The state directory could not be found or made, so there is nowhere honest to hold a lock.
    NoStateHome { reason: String },
    /// The file is there and the kernel said no for another reason.
    Unavailable { path: PathBuf, message: String },
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Contended { path } => write!(
                f,
                "`{}` is held by another instance: one sidecar per workspace, not two racing one tree",
                path.display()
            ),
            Self::NoStateHome { reason } => {
                write!(f, "no state directory to hold a lock in: {reason}")
            }
            Self::Unavailable { path, message } => {
                write!(f, "`{}` could not be locked: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for LockError {}

/// The lock that says this user already has a sidecar.
pub fn instance() -> Result<Lock, LockError> {
    let state = platform::state_dir().map_err(|reason| LockError::NoStateHome { reason })?;
    instance_in(&state)
}

/// The lock that says this workspace already has a sidecar.
pub fn workspace(root: &Path) -> Result<Lock, LockError> {
    let state = platform::state_dir().map_err(|reason| LockError::NoStateHome { reason })?;
    workspace_in(&state, root)
}

pub fn instance_in(state: &Path) -> Result<Lock, LockError> {
    acquire(&state.join(platform::INSTANCE_NAME))
}

pub fn workspace_in(state: &Path, root: &Path) -> Result<Lock, LockError> {
    let canonical = root
        .canonicalize()
        .map_err(|error| LockError::Unavailable {
            path: root.to_path_buf(),
            message: format!("the workspace path does not resolve: {error}"),
        })?;
    let dir = state.join(platform::WORKSPACE_DIR);
    std::fs::create_dir_all(&dir).map_err(|error| LockError::Unavailable {
        path: dir.clone(),
        message: format!("the lock directory could not be created: {error}"),
    })?;
    acquire(&dir.join(workspace_name(&canonical)))
}

/// A lock file named so a human can guess which workspace it is, and so two workspaces with the same
/// directory name cannot share a file. The suffix is a hash of the resolved path, because a name taken
/// from a path alone collides the moment a checkout is nested or renamed.
fn workspace_name(canonical: &Path) -> String {
    let tail = canonical
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "root".to_string());
    let readable: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(24)
        .collect();
    let readable = if readable.is_empty() {
        "workspace".to_string()
    } else {
        readable
    };
    format!(
        "{readable}-{:016x}.lock",
        fnv1a64(platform::path_bytes(canonical))
    )
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn acquire(path: &Path) -> Result<Lock, LockError> {
    let file = platform::open_lock_file(path).map_err(|error| LockError::Unavailable {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    match platform::try_flock(&file) {
        Ok(()) => {
            platform::write_holder(&file, &format!("{}\n", std::process::id())).map_err(
                |error| LockError::Unavailable {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                },
            )?;
            Ok(Lock {
                _held: file,
                path: path.to_path_buf(),
            })
        }
        Err(error) if platform::would_block(&error) => Err(LockError::Contended {
            path: path.to_path_buf(),
        }),
        Err(error) => Err(LockError::Unavailable {
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use super::{LockError, acquire, instance_in, workspace_in};

    fn scratch(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "felinum-lock-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("a scratch directory");
        path
    }

    #[test]
    fn a_second_holder_of_the_same_lock_is_refused_not_queued() {
        let state = scratch("contended");
        let held = instance_in(&state).expect("the first holder takes the lock");
        let error = instance_in(&state).expect_err("the second is refused while it is held");
        assert!(matches!(error, LockError::Contended { .. }), "{error}");
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
        drop(held);
    }

    #[test]
    fn a_released_lock_is_the_next_holders_to_take() {
        let state = scratch("released");
        let held = instance_in(&state).expect("the first holder takes the lock");
        drop(held);
        // Closing the descriptor is the release, and the kernel honours it — but a fork made anywhere in this
        // process has already copied that descriptor, and a copy keeps the claim alive until the child after
        // it reaches its exec. Other tests in this binary spawn children, so the first acquire can arrive
        // while such a copy is still open. The wait is for those copies to close, never for the lock to be
        // given up: a lock that stayed held is the failure this test exists to report.
        let deadline = Instant::now() + Duration::from_secs(5);
        let again = loop {
            match instance_in(&state) {
                Ok(lock) => break lock,
                Err(_) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(error) => panic!("a released lock stayed held: {error}"),
            }
        };
        assert_eq!(again.path(), state.join("instance.lock").as_path());
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
    }

    #[test]
    fn two_workspaces_do_not_share_one_lock() {
        let state = scratch("workspaces");
        let one = scratch("ws-one");
        let two = scratch("ws-two");
        let first = workspace_in(&state, &one).expect("the first workspace is locked");
        let second = workspace_in(&state, &two).expect("an unrelated workspace is not blocked");
        assert_ne!(first.path(), second.path());
        let same_again = workspace_in(&state, &one).expect_err("the same tree is held twice");
        assert!(
            matches!(same_again, LockError::Contended { .. }),
            "{same_again}"
        );
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
        std::fs::remove_dir_all(&one).expect("scratch cleaned");
        std::fs::remove_dir_all(&two).expect("scratch cleaned");
    }

    #[test]
    fn a_nested_checkout_and_its_parent_are_different_claims() {
        let state = scratch("nested");
        let outer = scratch("ws-outer");
        let inner = outer.join("inner");
        std::fs::create_dir_all(&inner).expect("the nested tree exists");
        let outer_lock = workspace_in(&state, &outer).expect("the outer tree is locked");
        let inner_lock =
            workspace_in(&state, &inner).expect("a directory inside it is another tree");
        assert_ne!(outer_lock.path(), inner_lock.path());
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
        std::fs::remove_dir_all(&outer).expect("scratch cleaned");
    }

    #[test]
    fn a_lock_file_says_who_holds_it_and_survives_the_read() {
        let state = scratch("label");
        let held = instance_in(&state).expect("the lock is taken");
        let label = std::fs::read_to_string(held.path()).expect("the label reads back");
        assert_eq!(label.trim(), std::process::id().to_string());
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
    }

    #[test]
    fn a_lock_of_a_tree_that_does_not_exist_is_refused_with_the_kernels_reason() {
        let state = scratch("missing");
        let absent = std::env::temp_dir().join("felinum-lock-test-absent-this-path-does-not-exist");
        let error = workspace_in(&state, &absent).expect_err("no such workspace");
        assert!(
            matches!(error, LockError::Unavailable { .. }),
            "a path that does not resolve is not contention: {error}"
        );
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
    }

    #[test]
    fn a_lock_file_that_cannot_be_opened_is_refused_rather_than_assumed_held() {
        let state = scratch("locked-out");
        let absent = state.join("no-such-directory").join("instance.lock");
        let error = acquire(&absent).expect_err("a lock needs somewhere to live");
        assert!(
            matches!(error, LockError::Unavailable { .. }),
            "the refusal should name the file it could not open: {error}"
        );
        std::fs::remove_dir_all(&state).expect("scratch cleaned");
    }
}
