//! Starting a child and stopping it again, which is the whole job of this crate.
//!
//! Two laws are kept here. A child leads a process group of its own, so cancelling a turn stops what the
//! child forked and not only the process the sidecar can see. And a stop is a ladder: the first rung is a
//! request the child may answer by cleaning up after itself, the second is unavoidable. The gap between
//! them is a duration the caller supplies, because nothing in this repository has yet measured how long an
//! honest cleanup takes, and a default written here would be an invented number the whole product then
//! depends on.

use std::io;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};
use std::time::{Duration, Instant};

use process_tree::{Group, Signal, group_gone};

use crate::env::EnvPlan;

/// One poll is cheap and one is not: a real `wait` would hang the caller when a child ignores both rungs,
/// so the ladder reads what the kernel already knows instead of blocking on it.
const REAP_TICK: Duration = Duration::from_millis(10);

/// A child that is running, with the group it leads.
#[derive(Debug)]
pub struct Running {
    group: Group,
}

impl Running {
    /// The pid, which is also the group id: the number a record writes to say what it stopped.
    pub fn id(&self) -> u32 {
        self.group.id()
    }

    /// Whether the direct child has exited, without waiting. A `None` code means a signal ended it, which
    /// is a different fact from exit code zero and never collapses into it.
    pub fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.group.poll()
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.group.wait()
    }

    pub fn stdout(&mut self) -> Option<ChildStdout> {
        self.group.stdout()
    }

    pub fn stderr(&mut self) -> Option<ChildStderr> {
        self.group.stderr()
    }

    /// The write end of the child's input. Whoever holds it decides when the child sees an end of input —
    /// which is the gentlest rung available, since a child that reads stdin exits on its own when that end
    /// closes, without any signal being sent to its group.
    pub fn stdin(&mut self) -> Option<ChildStdin> {
        self.group.stdin()
    }

    /// Ask the group to stop, wait `grace` for an answer, then end it. The same `grace` bounds the second
    /// rung, so a stop that needs both can take twice it — a caller with a wall to meet passes half.
    pub fn stop(mut self, grace: Duration) -> Stopped {
        if let Some(code) = self.reap_now() {
            return Stopped::Exited { code };
        }
        if let Err(error) = self.group.signal(Signal::Terminate)
            && !group_gone(&error)
        {
            return Stopped::Unconfirmed {
                message: format!("the group would not take the request: {error}"),
            };
        }
        if let Some(code) = self.reap_within(grace) {
            return Stopped::Terminated { code };
        }
        if let Err(error) = self.group.signal(Signal::Kill)
            && !group_gone(&error)
        {
            return Stopped::Unconfirmed {
                message: format!("the group would not take the end: {error}"),
            };
        }
        match self.reap_within(grace) {
            Some(code) => Stopped::Killed { code },
            None => Stopped::Unconfirmed {
                message: "the direct child is still running after the group was killed".to_string(),
            },
        }
    }

    fn reap_now(&mut self) -> Option<Option<i32>> {
        self.group.poll().ok().flatten().map(|status| status.code())
    }

    fn reap_within(&mut self, budget: Duration) -> Option<Option<i32>> {
        let deadline = Instant::now() + budget;
        loop {
            if let Some(code) = self.reap_now() {
                return Some(code);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(REAP_TICK);
        }
    }
}

/// How far the ladder had to go, and what the child returned when it stopped. Which rung worked is the
/// fact a record needs: a child that answered the request cleaned up, and one that had to be ended did
/// not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// It was already done before anything was asked.
    Exited { code: Option<i32> },
    /// The request was enough, or the group had nobody left by the time it was sent. Either way nothing
    /// had to be forced.
    Terminated { code: Option<i32> },
    /// It ignored the request and had to be ended.
    Killed { code: Option<i32> },
    /// The signal could not be delivered, or neither rung was answered. A stop that cannot be confirmed is
    /// stated, never reported as a clean end.
    Unconfirmed { message: String },
}

/// Start `command` with the resolved environment and nothing else, as the leader of its own process group.
/// The caller builds the command because the caller is whoever reads the child's stream, and this crate
/// has no opinion about where stdout goes.
pub fn start(command: &mut Command, env: &EnvPlan) -> io::Result<Running> {
    env.apply(command);
    Group::spawn(command).map(|group| Running { group })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::{Stopped, start};
    use crate::env::{EnvPlan, HOST_PREFIX};

    fn parent() -> Vec<(String, String)> {
        let path = std::env::var("PATH").expect("the test process has a PATH to hand");
        [
            ("PATH", path.as_str()),
            ("LANG", "en_US.UTF-8"),
            ("HOME", "/set-by-the-operator"),
            ("SECRET_TOKEN", "a value that must not ride"),
            ("FELINUM_AGENT_BIN", "the next binary over"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
    }

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        command
    }

    #[test]
    fn a_child_sees_the_plan_and_none_of_the_environment_it_was_started_in() {
        let plan = EnvPlan::resolve(["PATH", "LANG", "FELINUM_AGENT_BIN", "TERM"], parent());
        let mut running = start(&mut sh("printenv"), &plan).expect("printenv starts");
        let status = running.wait().expect("printenv exits");
        assert!(status.success(), "printenv itself failed: {status}");

        let reader = BufReader::new(running.stdout().expect("stdout was piped"));
        let names: Vec<String> = reader
            .lines()
            .map(|line| line.expect("a line of printenv"))
            .filter_map(|entry| entry.split('=').next().map(str::to_string))
            .collect();
        assert!(names.contains(&"PATH".to_string()), "{names:?}");
        assert!(
            names.contains(&"LANG".to_string()),
            "a second allowlisted name was dropped: {names:?}"
        );
        assert!(
            !names.contains(&"TERM".to_string()),
            "a name the parent does not carry should be absent, not empty"
        );
        assert!(
            !names.contains(&"HOME".to_string()),
            "an unlisted name reached a child: {names:?}"
        );
        assert!(
            !names.contains(&"SECRET_TOKEN".to_string()),
            "a credential-shaped name rode into a child"
        );
        assert!(
            !names.iter().any(|name| name.starts_with(HOST_PREFIX)),
            "a switch of the sidecar's own reached a child: {names:?}"
        );
    }

    #[test]
    fn a_child_that_answers_the_ask_needs_no_second_rung() {
        let running = start(&mut sh("sleep 30"), &EnvPlan::default()).expect("sleep starts");
        let stopped = running.stop(Duration::from_secs(10));
        assert!(
            matches!(stopped, Stopped::Terminated { code: None }),
            "a plain sleep takes SIGTERM, so the ladder must not report forcing it: {stopped:?}"
        );
    }

    #[test]
    fn a_child_that_ignores_the_ask_is_ended_and_the_ladder_says_so() {
        // The marker is the barrier. Asked before `trap` runs, the shell dies of TERM for a reason that has
        // nothing to do with this test, and the ladder would report the rung it did not need to use.
        let mut running = start(
            &mut sh("trap '' TERM; echo armed; sleep 30 & sleep 30 & wait"),
            &EnvPlan::default(),
        )
        .expect("the stubborn shell starts");
        let armed = BufReader::new(running.stdout().expect("stdout was piped"))
            .lines()
            .next()
            .expect("the shell prints its marker")
            .expect("the marker reads");
        assert_eq!(armed, "armed", "the shell had not ignored TERM yet");

        let stopped = running.stop(Duration::from_secs(3));
        assert!(
            matches!(stopped, Stopped::Killed { .. }),
            "a child that ignores TERM must be reported as forced, not as answered: {stopped:?}"
        );
    }

    #[test]
    fn a_child_that_was_already_done_reports_the_code_it_left_and_no_ask() {
        let mut running = start(&mut sh("exit 5"), &EnvPlan::default()).expect("sh starts");
        // Reaping is the barrier. stdout reaches end of file as the child leaves, but the ladder only avoids
        // a signal once `poll` can already see the exit, so a test that stops at the EOF asks nothing of that
        // ordering and passes or fails on how fast the scheduler is.
        let status = running.wait().expect("the child is reaped");
        assert_eq!(status.code(), Some(5), "the child left a different code");

        let stopped = running.stop(Duration::from_secs(5));
        assert_eq!(
            stopped,
            Stopped::Exited { code: Some(5) },
            "a child that exited before the ask must not be recorded as terminated by it"
        );
    }

    #[test]
    fn a_child_that_reads_its_input_leaves_when_that_input_ends() {
        let mut command = sh("cat");
        command.stdin(Stdio::piped());
        let mut running = start(&mut command, &EnvPlan::default()).expect("cat starts");
        let mut sink = running.stdin().expect("stdin was piped");
        let source = BufReader::new(running.stdout().expect("stdout was piped"));
        writeln!(sink, "one line").expect("the pipe takes the write");
        sink.flush().expect("the write reaches the child");
        let echo = source
            .lines()
            .next()
            .expect("the child echoes")
            .expect("the echo reads");
        assert_eq!(echo, "one line");

        drop(sink);
        let status = running.wait().expect("the child is reaped");
        assert!(
            status.success(),
            "the child did not leave on its own when the write end of its input closed: {status}"
        );
        assert_eq!(
            running.stop(Duration::from_secs(5)),
            Stopped::Exited { code: Some(0) },
            "a session that ends by closing input must reach the ladder as already gone, not as signalled"
        );
    }
}
