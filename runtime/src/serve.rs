//! The sidecar's loop: start a driver, keep one session open on it, and answer the lines someone sends.
//!
//! [`Live`] is the whole relationship with one child — the pipes, the handshake, the turns, the stop.
//! [`serve`] is the shape a parent process wants: plain text in on one side, framed events out on the
//! other. The REPL drives the same [`Live`] and renders it for a person instead.

use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

use protocol::{Event, Outcome, SCHEMA_VERSION, encode_line};

use serde_json::Value;
use supervisor::{EnvPlan, Running, Stopped, start};

use crate::Emit;
use crate::acp::{
    AcpError, Client, Decision, InitReport, PROTOCOL_VERSION, PermissionOption, Session, Update,
};
use crate::backend::Backend;
use crate::turn::{Turn, map_outcome};

/// The names a driver starts with. Everything else the sidecar was launched with is dropped, and a name
/// under the product's own prefix never rides however it is listed. A driver needs its own home to find its
/// sign-in state and its own cache to write into; it needs nothing else this machine happens to carry.
pub const CHILD_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TERM",
    "SHELL",
    "TMPDIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
];

/// How long each rung of the stop ladder waits on a driver. Closing the child's input is the ask, so this is
/// the patience owed to a driver that ignores it, and a stop that needs both rungs can take twice it. The
/// driver this build speaks leaves the instant its input ends — timed in the contract file, far inside this
/// ceiling — so the number bounds the unresponsive case and is never a budget for a turn.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// Build the environment a driver is born with out of the environment the sidecar has.
pub fn child_env(parent: impl IntoIterator<Item = (String, String)>) -> EnvPlan {
    EnvPlan::resolve(CHILD_ENV, parent)
}

/// The label a stream opens with. A driver runs inside a real directory, but the stream carries a name for it
/// and not the path: what crosses to a reader should not say where this machine keeps its files.
pub fn workspace_label(cwd: &Path) -> String {
    cwd.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "workspace".to_string())
}

/// Why a driver could not be put in front of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The child never gave up both pipes.
    Start(String),
    /// It started and answered, but not with the revision this build speaks. No version at all is a
    /// different sentence to read from a wrong one, so it is not collapsed into `found`.
    Refused { agent: String, found: Option<u64> },
    /// The pipe or the protocol failed before a session existed.
    Protocol(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Start(message) => write!(f, "the driver would not start: {message}"),
            Self::Refused { agent, found } => match found {
                Some(version) => write!(
                    f,
                    "{agent} speaks protocol version {version}, this build speaks {PROTOCOL_VERSION}"
                ),
                None => write!(
                    f,
                    "{agent} named no protocol version, so nothing was agreed to refuse"
                ),
            },
            Self::Protocol(message) => write!(f, "the handshake failed: {message}"),
        }
    }
}

impl std::error::Error for OpenError {}

/// One live driver: the child, the pipes, the session opened on it, and the counter that names its turns.
#[derive(Debug)]
pub struct Live {
    client: Client<ChildStdin, BufReader<ChildStdout>>,
    running: Running,
    report: InitReport,
    session: Session,
    backend: Backend,
    workspace: String,
    granted: EnvPlan,
    next_turn: u64,
}

impl Live {
    /// Start `backend` rooted at `cwd` and agree on the protocol before a session is asked for. A driver on
    /// another revision is stopped here, so nothing is ever prompted in a language the two sides have not
    /// confirmed they share.
    pub fn open(backend: &Backend, cwd: &Path) -> Result<Self, OpenError> {
        let mut command = Command::new(&backend.program);
        command
            .args(&backend.args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let granted = child_env(std::env::vars());
        let mut running =
            start(&mut command, &granted).map_err(|error| OpenError::Start(error.to_string()))?;
        let stdin = running
            .stdin()
            .ok_or_else(|| OpenError::Start("the child has no input pipe".to_string()))?;
        let stdout = running
            .stdout()
            .ok_or_else(|| OpenError::Start("the child has no output pipe".to_string()))?;
        let mut client = Client::new(stdin, BufReader::new(stdout));
        let report = match client.initialize() {
            Ok(report) => report,
            Err(error) => {
                retire(running, client);
                return Err(OpenError::Protocol(error.to_string()));
            }
        };
        if report.protocol_version != Some(PROTOCOL_VERSION) {
            retire(running, client);
            return Err(OpenError::Refused {
                agent: report.agent_name.clone(),
                found: report.protocol_version,
            });
        }
        let session = match client.new_session(cwd) {
            Ok(session) => session,
            Err(error) => {
                retire(running, client);
                return Err(OpenError::Protocol(error.to_string()));
            }
        };
        Ok(Self {
            client,
            running,
            report,
            session,
            backend: backend.clone(),
            workspace: workspace_label(cwd),
            granted,
            next_turn: 0,
        })
    }

    /// The environment names this driver was actually born with. A handoff card may ask for these and no
    /// others, and the honest answer to "was it granted?" is what the spawn carried, not what the plan
    /// hoped for.
    pub fn env_names(&self) -> impl Iterator<Item = &str> {
        self.granted.names()
    }

    pub fn report(&self) -> &InitReport {
        &self.report
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn backend(&self) -> &Backend {
        &self.backend
    }

    /// The frame a stream opens with. `workspace` is the leaf name of the directory the driver was rooted in
    /// and `backend` is the driver name the operator typed.
    pub fn stream_open(&self) -> Event {
        Event::StreamOpen {
            schema_version: SCHEMA_VERSION,
            workspace: self.workspace.clone(),
            backend: self.backend.driver.clone(),
        }
    }

    /// Run one turn, handing every frame to `emit` as soon as it is ready to be read. Who answers a
    /// permission request is the caller's decision; this layer only asks.
    pub fn run_turn(
        &mut self,
        text: &str,
        emit: Emit<'_>,
        ask: &mut dyn FnMut(&Value, &[PermissionOption]) -> Decision,
    ) -> Result<Outcome, AcpError> {
        self.next_turn += 1;
        let session_id = self.session.id.clone();
        let mut turn = Turn::new(&format!("t-{}", self.next_turn));
        emit(&turn.opened());
        let mut forward = |update: Update| {
            for event in turn.push(update) {
                emit(&event);
            }
        };
        match self.client.prompt(&session_id, text, &mut forward, ask) {
            Ok(answered) => {
                let outcome = map_outcome(&answered.stop_reason);
                for event in turn.finish(&answered) {
                    emit(&event);
                }
                Ok(outcome)
            }
            Err(error) => {
                for event in turn.abort(&error.to_string()) {
                    emit(&event);
                }
                Err(error)
            }
        }
    }

    /// End the session.
    pub fn close(self) -> Stopped {
        let Live {
            client, running, ..
        } = self;
        retire(running, client)
    }
}

/// Let a child go, whether or not it ever got a session. Dropping the client closes the driver's input, which
/// is the gentlest ask available, and the ladder is what follows if the driver stays anyway. A driver that
/// was refused mid-handshake still holds a process group, so every exit from [`Live::open`] that did not
/// produce a session runs through here.
fn retire(running: Running, client: Client<ChildStdin, BufReader<ChildStdout>>) -> Stopped {
    drop(client);
    running.stop(STOP_GRACE)
}

/// Write one event as a frame and push it out at once: a reader of a live stream should not wait for a
/// buffer to fill before the next line appears.
pub fn emit(writer: &mut impl Write, event: &Event) -> io::Result<()> {
    let bytes = encode_line(event).map_err(|error| io::Error::other(error.to_string()))?;
    writer.write_all(&bytes)?;
    writer.flush()
}

/// Answer plain text lines with frames until the input ends.
///
/// This is the shape a parent process drives: nothing inbound is modelled on the wire, so the parent sends a
/// prompt as a line and reads events back. `turn` runs one prompt and says how it ended; the stream closes
/// with the outcome of the last turn it saw, or a clean close when the input ended without one. A turn's
/// frames are held until it returns so a write failure travels out of the loop instead of being swallowed
/// halfway through a stream, and every frame is pushed out on its own: a reader of a live stream should not
/// wait on a buffer.
pub fn serve(
    open: &Event,
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    turn: &mut dyn FnMut(&str, Emit<'_>) -> Outcome,
) -> io::Result<Outcome> {
    emit(writer, open)?;
    let mut closing = Outcome::Completed;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let mut frames = Vec::new();
        closing = turn(line.trim_end(), &mut |event| frames.push(event.clone()));
        for event in &frames {
            emit(writer, event)?;
        }
    }
    emit(writer, &Event::StreamClosed { outcome: closing })?;
    Ok(closing)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use protocol::{LogLevel, Timing, ToolStatus, decode_all};
    use serde_json::json;

    use super::*;

    /// A scratch root whose leaf is the tag: a stream is labelled by the directory name, so the tests read
    /// that label back out of the frame.
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("felinum-serve").join(tag);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a scratch directory is created");
        dir
    }

    fn script(dir: &Path, name: &str, body: &str) -> Backend {
        let path = dir.join(name);
        fs::write(&path, body).expect("a fake driver is written");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("it is runnable");
        Backend {
            driver: "fake".to_string(),
            program: path,
            args: vec!["acp".to_string()],
        }
    }

    fn frames(bytes: &[u8]) -> Vec<Event> {
        decode_all(bytes).expect("the stream the loop wrote decodes")
    }

    fn open_frame() -> Event {
        Event::StreamOpen {
            schema_version: SCHEMA_VERSION,
            workspace: "scratch".to_string(),
            backend: "opencode".to_string(),
        }
    }

    #[test]
    fn a_driver_is_started_with_the_listed_names_and_none_of_the_rest() {
        let plan = child_env([
            ("PATH".to_string(), "/usr/bin".to_string()),
            ("HOME".to_string(), "/set-by-the-operator".to_string()),
            (
                "SECRET_TOKEN".to_string(),
                "a value that must not ride".to_string(),
            ),
            ("PWD".to_string(), "/somewhere".to_string()),
            ("FELINUM_AGENT_BIN".to_string(), "a switch".to_string()),
        ]);
        assert_eq!(
            plan.names().collect::<Vec<&str>>(),
            ["HOME", "PATH"],
            "the plan is the listed names the parent actually carries"
        );
        assert_eq!(plan.get("SECRET_TOKEN"), None);
        assert_eq!(plan.get("PWD"), None);
        assert_eq!(plan.get("FELINUM_AGENT_BIN"), None);
    }

    #[test]
    fn the_child_list_names_no_switch_of_the_sidecars_own() {
        assert!(
            CHILD_ENV.iter().all(|name| !name.starts_with("FELINUM_")),
            "the list a driver is built from carries a switch of the sidecar's own: {CHILD_ENV:?}"
        );
    }

    #[test]
    fn a_stream_is_labelled_by_the_directory_name_and_not_its_path() {
        assert_eq!(
            workspace_label(Path::new("/somewhere/deep/project")),
            "project"
        );
        assert_eq!(workspace_label(Path::new("/")), "workspace");
        assert_eq!(workspace_label(Path::new("")), "workspace");
        let label = workspace_label(Path::new("/some/operator/repos/notes"));
        assert!(
            !label.contains('/'),
            "a label that crosses the wire must not be a path: {label}"
        );
    }

    #[test]
    fn every_frame_reaches_the_reader_before_the_next_one_is_ready() {
        let mut screen = Pushed::default();
        for event in [
            open_frame(),
            Event::TextDelta {
                turn_id: "t-1".to_string(),
                text: "xin".to_string(),
            },
            Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Completed,
                timing: Timing {
                    seconds: Some(1),
                    tokens: None,
                    credits: None,
                },
            },
        ] {
            emit(&mut screen, &event).expect("the frame is written");
            assert!(
                screen.held.is_empty(),
                "a frame stayed in the buffer: {} line(s) unread by the parent",
                screen.held.len(),
            );
        }
        assert_eq!(
            decode_all(&screen.shown).expect("the stream reads back"),
            decode_all(&screen.all()).expect("the same bytes in order"),
        );
    }

    /// A pipe that only carries what has been pushed out, which is what a parent reading the sidecar sees.
    #[derive(Default)]
    struct Pushed {
        held: Vec<u8>,
        shown: Vec<u8>,
    }

    impl Pushed {
        fn all(&self) -> Vec<u8> {
            let mut both = self.shown.clone();
            both.extend_from_slice(&self.held);
            both
        }
    }

    impl Write for Pushed {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.held.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.shown.append(&mut self.held);
            Ok(())
        }
    }

    #[test]
    fn the_loop_opens_a_stream_answers_each_line_and_closes_it() {
        let mut written = Vec::new();
        let mut prompts = Vec::new();
        let closing = serve(
            &open_frame(),
            &mut "\nfirst prompt\nsecond\n".as_bytes(),
            &mut written,
            &mut |text, emit| {
                prompts.push(text.to_string());
                let turn_id = format!("t-{}", prompts.len());
                emit(&Event::TurnStarted {
                    turn_id: turn_id.clone(),
                });
                emit(&Event::TextDelta {
                    turn_id: turn_id.clone(),
                    text: format!("answered {text}"),
                });
                emit(&Event::TurnFinished {
                    turn_id,
                    outcome: Outcome::Completed,
                    timing: Timing {
                        seconds: Some(1),
                        tokens: None,
                        credits: None,
                    },
                });
                Outcome::Completed
            },
        )
        .expect("the loop runs");
        assert_eq!(closing, Outcome::Completed);
        assert_eq!(prompts, ["first prompt", "second"]);
        let seen = frames(&written);
        assert_eq!(seen.first(), Some(&open_frame()));
        assert_eq!(
            seen.last(),
            Some(&Event::StreamClosed {
                outcome: Outcome::Completed
            })
        );
        assert_eq!(
            seen.iter()
                .filter(|event| matches!(event, Event::TurnStarted { .. }))
                .count(),
            2,
            "a blank line spent a turn"
        );
        assert_eq!(
            seen.len(),
            1 + 2 * 3 + 1,
            "the frame list drifted: {seen:?}"
        );
    }

    #[test]
    fn a_stream_closes_with_the_outcome_of_the_last_turn() {
        let mut written = Vec::new();
        let closing = serve(
            &open_frame(),
            &mut "work\n".as_bytes(),
            &mut written,
            &mut |_text, emit| {
                emit(&Event::Log {
                    turn_id: None,
                    level: LogLevel::Error,
                    message: "the driver died".to_string(),
                });
                Outcome::Failed
            },
        )
        .expect("the loop runs");
        assert_eq!(closing, Outcome::Failed);
        assert_eq!(
            frames(&written).last(),
            Some(&Event::StreamClosed {
                outcome: Outcome::Failed
            }),
            "a stream that ended on a failed turn reads as a clean close"
        );
    }

    #[test]
    fn a_writer_that_refuses_ends_the_loop_before_the_first_turn() {
        let mut written = ClosedPipe::default();
        let error = serve(
            &open_frame(),
            &mut "prompt\n".as_bytes(),
            &mut written,
            &mut |_text, emit| {
                emit(&Event::TurnStarted {
                    turn_id: "t-1".to_string(),
                });
                Outcome::Completed
            },
        )
        .expect_err("nobody is reading");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(
            written.attempts, 1,
            "the loop kept prompting after the stream refused the open frame"
        );
    }

    #[derive(Default)]
    struct ClosedPipe {
        attempts: usize,
    }

    impl Write for ClosedPipe {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.attempts += 1;
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "nobody is reading",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A driver that answers the handshake and one prompt in the shapes the real capture showed, then stays up
    /// for the next request and leaves with code 0 when the sidecar asks. The measured driver left with code 0
    /// one rung earlier, on the end of its input, and both crates below pin that path; this child has to still
    /// be running when `close` arrives, or the rung the test reads is the scheduler's rather than the ladder's.
    /// Its handler is the script's first line so that no frame can reach the sidecar before it exists, since a
    /// signal landing in that gap ends the child outright and only the exit code tells the two apart.
    fn answering_driver(dir: &Path) -> Backend {
        let update = |body: Value| json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_fake","update":body}});
        let thought = update(
            json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"checking"}}),
        );
        let tool = update(
            json!({"sessionUpdate":"tool_call","toolCallId":"call-1","name":"list_dir","title":"list files","kind":"execute","status":"pending","rawInput":{"path":"."}}),
        );
        let done = update(
            json!({"sessionUpdate":"tool_call_update","toolCallId":"call-1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"2 entries"}}]}),
        );
        let message = update(
            json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"xin chào"}}),
        );
        let answer = json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn","usage":{"totalTokens":120}}});
        script(
            dir,
            "felinum-fake-acp",
            &format!(
                r#"#!/bin/sh
trap 'exit 0' TERM
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":1,"agentInfo":{{"name":"Fake","version":"0.0.9"}},"authMethods":[{{"id":"fake-login"}}]}}}}'
      ;;
    *'"method":"session/new"'*)
      printf '%s\n' '{{"jsonrpc":"2.0","id":2,"result":{{"sessionId":"ses_fake","configOptions":[{{"id":"model","name":"Model","currentValue":"fake/cheap"}}]}}}}'
      ;;
    *'"method":"session/prompt"'*)
      printf '%s\n' '{thought}' '{tool}' '{done}' '{message}' '{answer}'
      sleep 30 &
      wait
      ;;
  esac
done
"#
            ),
        )
    }

    #[test]
    fn a_child_started_through_the_ladder_answers_a_turn_and_leaves() {
        let dir = scratch("child");
        let backend = answering_driver(&dir);
        let mut live = Live::open(&backend, &dir).expect("the fake driver shakes hands");
        assert_eq!(live.report().agent_name, "Fake");
        assert_eq!(live.report().agent_version, "0.0.9");
        assert_eq!(live.report().protocol_version, Some(PROTOCOL_VERSION));
        assert_eq!(live.session().id, "ses_fake");
        assert_eq!(live.report().auth_methods, ["fake-login"]);
        assert_eq!(
            live.session()
                .config
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<&str>>(),
            ["model"]
        );
        assert_eq!(
            live.stream_open(),
            Event::StreamOpen {
                schema_version: SCHEMA_VERSION,
                workspace: "child".to_string(),
                backend: "fake".to_string(),
            }
        );

        let mut seen = Vec::new();
        let outcome = live
            .run_turn(
                "liệt kê tệp",
                &mut |event| seen.push(event.clone()),
                &mut |_call, _options| Decision::Deny,
            )
            .expect("the fake driver answers");
        assert_eq!(outcome, Outcome::Completed);
        let text: String = seen
            .iter()
            .filter_map(|event| match event {
                Event::TextDelta { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "xin chào");
        assert!(
            seen.iter().any(|event| matches!(
                event,
                Event::ToolCall { tool, call_id, .. } if tool == "list_dir" && call_id == "call-1"
            )),
            "the tool call never reached the stream: {seen:?}"
        );
        assert!(
            seen.iter().any(|event| matches!(
                event,
                Event::ToolResult { status: ToolStatus::Completed, summary, .. }
                    if summary == "2 entries"
            )),
            "the tool result never reached the stream: {seen:?}"
        );
        assert!(
            seen.iter().any(|event| matches!(
                event,
                Event::Log { level: LogLevel::Info, message, .. } if message == "reasoning: checking"
            )),
            "a thought arrived with nowhere to be read: {seen:?}"
        );
        let finished = seen
            .iter()
            .find_map(|event| match event {
                Event::TurnFinished {
                    outcome,
                    timing,
                    turn_id,
                } => Some((*outcome, *timing, turn_id.clone())),
                _ => None,
            })
            .expect("the turn ended on the stream");
        assert_eq!(finished.0, Outcome::Completed);
        assert_eq!(
            finished.2, "t-1",
            "a turn is named by the sidecar's own counter"
        );
        assert_eq!(
            finished.1.tokens,
            Some(120),
            "the token count the driver reported was dropped"
        );
        assert_eq!(
            finished.1.credits, None,
            "a driver that reports no credit cannot be charged one here"
        );

        let stopped = live.close();
        // A rung records where the death was confirmed, not which signal was sent, so an ask that was really a
        // kill still reads `Terminated`. The code is what separates them: this driver cleans up on request and
        // leaves its own code behind, and one taken by force leaves none.
        assert_eq!(
            stopped,
            Stopped::Terminated { code: Some(0) },
            "a driver that cleans up when asked has to be reported as having answered the ask"
        );
        fs::remove_dir_all(&dir).expect("the scratch directory goes away");
    }

    #[test]
    fn a_driver_on_another_protocol_revision_is_refused() {
        // The reply has to be one the driver was asked for: unsolicited, the child can leave before the
        // sidecar's write lands and a broken pipe is what gets reported instead of this revision.
        let dir = scratch("refused");
        let backend = script(
            &dir,
            "felinum-wrong-version",
            r#"#!/bin/sh
read -r _
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":2,"agentInfo":{"name":"Future","version":"9.0"}}}'
"#,
        );
        let error = Live::open(&backend, &dir).expect_err("version 2 is not version 1");
        assert_eq!(
            error,
            OpenError::Refused {
                agent: "Future".to_string(),
                found: Some(2)
            }
        );
        assert!(
            error.to_string().contains("speaks protocol version 2"),
            "the refusal does not say what it saw: {error}"
        );
        fs::remove_dir_all(&dir).expect("the scratch directory goes away");
    }

    #[test]
    fn a_driver_that_names_no_revision_is_refused_too() {
        // The reply has to be one the driver was asked for: unsolicited, the child can leave before the
        // sidecar's write lands and a broken pipe is what gets reported instead of this revision.
        let dir = scratch("silent");
        let backend = script(
            &dir,
            "felinum-no-version",
            r#"#!/bin/sh
read -r _
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"agentInfo":{"name":"Mute","version":"1.0"}}}'
"#,
        );
        let error =
            Live::open(&backend, &dir).expect_err("an unagreed version is not an agreement");
        assert_eq!(
            error,
            OpenError::Refused {
                agent: "Mute".to_string(),
                found: None
            }
        );
        assert!(
            error.to_string().contains("named no protocol version"),
            "the two refusals read the same: {error}"
        );
        fs::remove_dir_all(&dir).expect("the scratch directory goes away");
    }

    #[test]
    fn a_refusal_still_stops_the_child_it_started() {
        let dir = scratch("stubborn");
        let path = dir.join("felinum-lingers");
        fs::write(
            &path,
            r#"#!/bin/sh
trap '' TERM
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":7,"agentInfo":{"name":"Linger","version":"0"}}}'
sleep 30 & sleep 30 & wait
"#,
        )
        .expect("a stubborn driver is written");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("it runs");
        let mut command = Command::new(&path);
        command
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut running =
            start(&mut command, &child_env(std::iter::empty())).expect("the driver starts");
        let stdin = running.stdin().expect("stdin was piped");
        let stdout = running.stdout().expect("stdout was piped");
        let client = Client::new(stdin, BufReader::new(stdout));
        let stopped = retire(running, client);
        assert!(
            !matches!(stopped, Stopped::Unconfirmed { .. }),
            "a driver left behind by a refusal is still on the machine: {stopped:?}"
        );
        fs::remove_dir_all(&dir).expect("the scratch directory goes away");
    }
}
