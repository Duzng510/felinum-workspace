//! Operating-system primitives, and the only module in this crate that names one.
//!
//! Everything here is thin on purpose: a call the kernel already defines, wrapped so the rest of the
//! crate can hold a `File` and a `PathBuf` instead of a descriptor. The law lives in `locks`, `env` and
//! `child`.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The locks, the store and the wire captures all hold the text of turns taken on this machine, so
/// nothing they land in is readable by anyone else on it.
const DIR_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

/// The one lock per user, sitting directly in the state directory.
pub(crate) const INSTANCE_NAME: &str = "instance.lock";
/// The directory holding one lock per workspace, so a workspace name never shares a level with the
/// instance lock or with a store the same crate writes.
pub(crate) const WORKSPACE_DIR: &str = "workspaces";

/// Where this product keeps state that outlives a checkout: `$XDG_STATE_HOME/felinum`, falling back to
/// `.local/state/felinum` under the home directory. An error names what was wrong with the environment
/// instead of quoting a path, because the caller writes a log line, not a fixture.
pub(crate) fn state_dir() -> Result<PathBuf, String> {
    let root = match std::env::var_os("XDG_STATE_HOME") {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(&value);
            if !path.is_absolute() {
                return Err("`XDG_STATE_HOME` is set but is not an absolute path".to_string());
            }
            path
        }
        _ => match std::env::var_os("HOME") {
            Some(home) if !home.is_empty() => PathBuf::from(home).join(".local/state"),
            _ => return Err("neither `XDG_STATE_HOME` nor `HOME` names a directory".to_string()),
        },
    };
    let dir = root.join("felinum");
    DirBuilder::new()
        .mode(DIR_MODE)
        .recursive(true)
        .create(&dir)
        .map_err(|error| format!("the state directory could not be created: {error}"))?;
    Ok(dir)
}

/// Open a lock file, creating it private to the user. Opening is not the claim: two processes both get a
/// file here and exactly one of them gets `try_flock`.
///
/// No truncate on open — that would erase the current holder's label from a process that is about to be
/// refused.
pub(crate) fn open_lock_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .mode(FILE_MODE)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Take the exclusive lock or report at once. Blocking is not offered: a sidecar waiting on a lock looks
/// exactly like one doing work, and the answer to contention belongs to whoever asked.
pub(crate) fn try_flock(file: &File) -> io::Result<()> {
    let result = unsafe { libc::flock(file.as_fd().as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Whether an error says somebody else holds the lock right now. `EACCES` is included because a kernel
/// may answer that to a non-blocking `flock` where another answers `EWOULDBLOCK`; `EAGAIN` is the same
/// number here, so it is not listed a second time.
pub(crate) fn would_block(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::EWOULDBLOCK) | Some(libc::EACCES)
    )
}

/// Record who holds the lock, for a human reading it later. The bytes are a label: the lock itself is
/// the kernel's and it is gone as soon as this process' descriptor closes.
pub(crate) fn write_holder(file: &File, label: &str) -> io::Result<()> {
    file.set_len(0)?;
    file.write_all_at(label.as_bytes(), 0).map(|_| ())
}

/// The bytes of a path, for naming a lock file after a workspace without deciding what its characters
/// mean as text.
pub(crate) fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}
