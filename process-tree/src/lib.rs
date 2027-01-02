//! The process-group adapter every spawn in this product delegates to.
//!
//! A child that shares the sidecar's process group cannot be stopped: signalling it leaves whatever it
//! forked behind, and signalling the group kills the sidecar. So a group is created here, at the one
//! place a child is born, and the only way to signal a child is through its group. Callers get no
//! handle to the raw process that would let them skip that.
//!
//! Linux only, by repository law: there is no second platform to adapt and no `#[cfg]` here standing in
//! for one.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};

/// How hard to ask a group to stop. The two numbers exist because a process that means to ignore the
/// first does not make the second wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Ask. A child that is willing to clean up takes this one.
    Terminate,
    /// Do not ask. The kernel ends the process without running anything of it.
    Kill,
}

impl Signal {
    fn number(self) -> libc::c_int {
        match self {
            Self::Terminate => libc::SIGTERM,
            Self::Kill => libc::SIGKILL,
        }
    }
}

/// A child plus the group it leads. The group id equals the child pid because the child is made a group
/// leader at the instant it is created, before any program of its own can fork.
#[derive(Debug)]
pub struct Group {
    child: Child,
}

impl Group {
    /// Start `command` as the leader of a new process group. Anything the child forks inherits that
    /// group, which is what makes a single signal enough to empty it.
    pub fn spawn(command: &mut Command) -> io::Result<Self> {
        command.process_group(0);
        let child = command.spawn()?;
        Ok(Self { child })
    }

    /// The group id: also the child's pid, also the number a later reader writes into a record to say
    /// what it stopped.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Send `signal` to every member of the group. A group with nobody left reports [`group_gone`]; the
    /// caller is racing its own child's exit, which is a normal outcome of asking something to stop.
    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        let result = unsafe { libc::killpg(self.id() as libc::pid_t, signal.number()) };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Whether the direct child has exited, without waiting.
    pub fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Wait for the direct child. Grandchildren are not waited for here: they have no parent left to
    /// report to once the group is signalled, and the group — not the pid — is the unit this adapter
    /// stops.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.child.wait()
    }

    /// The pipe a child was started with, moved out to whoever reads it. Taking it leaves the group handle
    /// intact, so reading a stream and stopping the process that writes it stay separate acts.
    pub fn stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// The pipe a child reads from. Whoever holds it decides when the child sees an end of input: dropping
    /// it is the request, and the ladder in `supervisor` is what follows if the child ignores it.
    pub fn stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }
}

/// Whether a process still counts as running. A zombie holds its pid while telling nothing, so a
/// survivor of a killed group would read as alive to a caller deciding whether a stop worked.
pub fn alive(pid: u32) -> bool {
    let mut stat = match std::fs::File::open(format!("/proc/{pid}/stat")) {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut text = String::new();
    if std::io::Read::read_to_string(&mut stat, &mut text).is_err() {
        return false;
    }
    // Field three is the state, and the comm field before it may hold spaces, so the tail is read from
    // the last parenthesis rather than by splitting on whitespace.
    text.rfind(')')
        .is_some_and(|end| text.as_bytes().get(end + 2) != Some(&b'Z'))
}

/// Whether a signal failed because the group had nobody left in it — the caller racing its own child's
/// exit, which is a normal outcome of asking something to stop.
pub fn group_gone(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::ESRCH)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use crate::{Group, Signal, alive, group_gone};

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.arg("-c").arg(script).stdout(Stdio::piped());
        command
    }

    /// A grandchild outlives a kill aimed at its parent alone, so a test that reads its pid off the
    /// child's stdout proves whether the group or only one process was signalled.
    fn spawn_with_grandchild() -> (Group, u32) {
        let mut group = Group::spawn(&mut shell("sleep 30 & echo $!; wait")).expect("sh spawns");
        let line = BufReader::new(group.child.stdout.take().expect("stdout is piped"))
            .lines()
            .next()
            .expect("the child prints a pid")
            .expect("the line reads");
        let grandchild = line.trim().parse().expect("the pid is a number");
        (group, grandchild)
    }

    fn gone(pid: u32, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        while Instant::now() < deadline {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        !alive(pid)
    }

    /// Field five of `/proc/<pid>/stat` is the process group, and the comm field before it may hold
    /// spaces, so the tail is read from the last parenthesis rather than by splitting the line.
    fn pgrp(pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let tail = stat.get(stat.rfind(')')? + 2..)?;
        tail.split_whitespace().nth(2)?.parse().ok()
    }

    #[test]
    fn a_child_leads_a_group_that_is_not_the_sidecars() {
        let mut group = Group::spawn(&mut shell("sleep 30")).expect("sh spawns");
        let pid = group.id();
        let led = pgrp(pid).expect("the child is running, so the kernel knows its group");
        let ours = pgrp(std::process::id()).expect("the test process has a group of its own");
        assert_eq!(
            led, pid,
            "the child must lead the group named by its own pid, or `killpg` of the pid this crate hands back misses it"
        );
        assert_ne!(
            led, ours,
            "the child joined the group of the process that started it, so stopping it would stop the sidecar"
        );
        group.signal(Signal::Kill).expect("the group takes the end");
        group.wait().expect("the child is reaped");
    }

    #[test]
    fn one_signal_empties_the_group_including_what_the_child_forked() {
        let (mut group, grandchild) = spawn_with_grandchild();
        assert!(
            alive(grandchild),
            "the grandchild should be running before the stop"
        );
        group
            .signal(Signal::Kill)
            .expect("the group takes a signal");
        group.wait().expect("the direct child is reaped");
        assert!(
            gone(grandchild, Duration::from_secs(5)),
            "pid {grandchild} survived a signal sent to its group"
        );
    }

    #[test]
    fn a_direct_child_reports_the_code_it_exited_with() {
        let mut group = Group::spawn(&mut shell("exit 3")).expect("sh spawns");
        let status = group.wait().expect("the child is waited for");
        assert_eq!(status.code(), Some(3));
    }

    #[test]
    fn a_child_reads_what_is_written_and_sees_the_input_end() {
        let mut command = shell("cat");
        command.stdin(Stdio::piped());
        let mut group = Group::spawn(&mut command).expect("sh spawns");
        let mut sink = group.stdin().expect("stdin is piped");
        let source = BufReader::new(group.stdout().expect("stdout is piped"));
        writeln!(sink, "one line").expect("the pipe takes the write");
        sink.flush().expect("the write reaches the child");
        let line = source
            .lines()
            .next()
            .expect("the child echoes")
            .expect("the echo reads");
        assert_eq!(line, "one line");
        drop(sink);
        let status = group.wait().expect("the child is reaped");
        assert!(
            status.success(),
            "the child kept running after the write end of its own input closed"
        );
    }

    #[test]
    fn signalling_a_group_that_is_already_gone_reports_the_missing_group() {
        let mut group = Group::spawn(&mut shell("exit 0")).expect("sh spawns");
        group.wait().expect("the child is reaped first");
        let error = group
            .signal(Signal::Terminate)
            .expect_err("an empty group takes nothing");
        assert!(
            group_gone(&error),
            "the error should name a missing group: {error}"
        );
    }
}
