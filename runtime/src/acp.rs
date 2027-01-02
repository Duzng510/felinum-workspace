//! The ACP side of the bridge: JSON-RPC 2.0, one object per line, over the two pipes of a child the
//! supervisor started.
//!
//! Nothing here opens a socket or decides a policy. The client speaks the revision named by
//! [`PROTOCOL_VERSION`], sorts what comes back into answer, progress and request, and hands every decision
//! that belongs to a person to a callback. A frame that cannot be sorted ends the call: a stream allowed to
//! continue past a frame nobody understood has already lost sync with the writer.

use std::fmt;
use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

/// The ACP revision this build speaks. An agent reporting any other value is refused by the caller, because
/// the field names below are what this revision spells them with, and guessing at another one is how a
/// silent breakage starts.
pub const PROTOCOL_VERSION: u64 = 1;

/// The notification a turn reports its progress through.
const SESSION_UPDATE: &str = "session/update";

/// The one request an agent may send us mid-turn, and the only one this client answers.
const REQUEST_PERMISSION: &str = "session/request_permission";

/// Why a call did not complete. Each arm names what the stream actually carried, because whoever reads a
/// refused turn needs to know whether the agent said no, the pipe closed, or the bytes made no sense.
#[derive(Debug, Clone, PartialEq)]
pub enum AcpError {
    /// A read or a write failed for the reason the operating system reported.
    Transport(String),
    /// The agent closed its output while an answer was outstanding.
    UnexpectedEof,
    /// A line arrived that is neither an answer, a progress message nor a request.
    UnusableFrame { line: String },
    /// An answer came for a request nobody is waiting on. Reordering it would let one turn's result be
    /// read as another's, so the call stops instead.
    OutOfOrder { expected: i64, found: Value },
    /// The agent answered with a JSON-RPC error object.
    AgentError { code: i64, message: String },
}

impl fmt::Display for AcpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(message) => write!(f, "the pipe to the agent failed: {message}"),
            Self::UnexpectedEof => write!(f, "the agent closed its output mid-answer"),
            Self::UnusableFrame { line } => {
                write!(
                    f,
                    "a frame arrived that is neither answer nor request: {line}"
                )
            }
            Self::OutOfOrder { expected, found } => write!(
                f,
                "an answer came for {found} while request {expected} was still outstanding"
            ),
            Self::AgentError { code, message } => {
                write!(f, "the agent refused with code {code}: {message}")
            }
        }
    }
}

impl std::error::Error for AcpError {}

/// One inbound frame, sorted by the JSON-RPC role it plays.
#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    /// An answer to a request we sent.
    Response {
        id: Value,
        outcome: Result<Value, (i64, String)>,
    },
    /// A one-way message, which is how a turn reports progress.
    Notification { method: String, params: Value },
    /// A request from the agent — the direction that has to be answered before anything moves.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
}

/// What the agent says about itself before a session exists.
#[derive(Debug, Clone, PartialEq)]
pub struct InitReport {
    /// Absence is its own answer: an agent that names no revision is not speaking a known one.
    pub protocol_version: Option<u64>,
    pub agent_name: String,
    pub agent_version: String,
    /// The sign-in routes the agent offers, by its own ids. The sidecar never runs one of them.
    pub auth_methods: Vec<String>,
}

/// A choice the agent lets the operator make, reduced to what the ready line has to print.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigOption {
    pub id: String,
    pub current: String,
}

/// A live session: the id every later request carries, plus the knobs the agent reported with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub config: Vec<ConfigOption>,
}

/// One button an agent offers when it asks permission, as the request declared it.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    pub kind: String,
}

/// What the caller decided about one permission request. The client turns it into an option the agent
/// itself listed, so an answer never invents a choice that agent cannot honour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    /// The operator pointed at one of the buttons the agent listed, and that button is the answer. Named by
    /// the id the agent sent rather than by a position, so a widened grant cannot come out of a choice that
    /// was narrower than the one `Allow` would have selected.
    Choose {
        option_id: String,
    },
}

/// What a turn's progress looked like from outside, reduced to the parts the event stream carries.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Model output meant for the human.
    Message {
        text: String,
    },
    /// Model output the agent labels as its own reasoning.
    Thought {
        text: String,
    },
    ToolCall {
        id: String,
        name: Option<String>,
        input: Value,
    },
    ToolUpdate {
        id: String,
        name: Option<String>,
        status: String,
        output: Option<String>,
    },
    Info {
        title: String,
    },
    Usage {
        used: u64,
        size: u64,
    },
    /// A progress line naming something this build has no event for. Kept rather than dropped, so a capture
    /// can still say what the agent reported instead of going quiet on it.
    Other {
        kind: String,
    },
}

/// What a finished turn reported about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnOutcome {
    /// The agent's own word for why it stopped. The raw string is kept so a refusal and a length cap cannot
    /// collapse into the same outcome.
    pub stop_reason: String,
    /// Tokens the agent reported for the turn, absent when it reported none.
    pub tokens: Option<u64>,
}

/// One ACP connection: the write end of a child's input, the read end of its output, and the counter that
/// numbers our requests. Generic over the pipes so a test can feed it a transcript and a caller can hand it
/// a real child.
#[derive(Debug)]
pub struct Client<W: Write, R: BufRead> {
    pub(crate) sink: W,
    pub(crate) source: R,
    next_id: i64,
}

impl<W: Write, R: BufRead> Client<W, R> {
    pub fn new(sink: W, source: R) -> Self {
        Self {
            sink,
            source,
            next_id: 1,
        }
    }

    /// The handshake, and nothing else: no session exists yet, so nothing of a turn can be in flight.
    pub fn initialize(&mut self) -> Result<InitReport, AcpError> {
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}},
        });
        let result = self.call("initialize", params)?;
        Ok(InitReport {
            protocol_version: result.get("protocolVersion").and_then(Value::as_u64),
            agent_name: text_at(&result, &["agentInfo", "name"]),
            agent_version: text_at(&result, &["agentInfo", "version"]),
            auth_methods: result
                .get("authMethods")
                .and_then(Value::as_array)
                .map(|methods| {
                    methods
                        .iter()
                        .map(|method| text_at(method, &["id"]))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// Open a session rooted at `cwd`. The agent's own configuration choices come back with it: a model or a
    /// mode the operator can see is one the operator can be asked about.
    pub fn new_session(&mut self, cwd: &Path) -> Result<Session, AcpError> {
        let params = json!({"cwd": cwd.display().to_string(), "mcpServers": []});
        let result = self.call("session/new", params)?;
        Ok(Session {
            id: text_at(&result, &["sessionId"]),
            config: config_options(&result),
        })
    }

    /// Send one prompt and read until its answer arrives, forwarding progress as it goes and handing every
    /// permission request to `ask`.
    pub fn prompt(
        &mut self,
        session_id: &str,
        text: &str,
        on_update: &mut dyn FnMut(Update),
        ask: &mut dyn FnMut(&Value, &[PermissionOption]) -> Decision,
    ) -> Result<TurnOutcome, AcpError> {
        let params = json!({
            "sessionId": session_id,
            "prompt": [{"type": "text", "text": text}],
        });
        let expected = self.send("session/prompt", params)?;
        let wanted = Value::from(expected);
        loop {
            match self.read()? {
                Inbound::Response { id, outcome } if id == wanted => {
                    let result = outcome
                        .map_err(|(code, message)| AcpError::AgentError { code, message })?;
                    return Ok(turn_outcome(result));
                }
                Inbound::Response { id, .. } => {
                    return Err(AcpError::OutOfOrder {
                        expected,
                        found: id,
                    });
                }
                Inbound::Notification { method, params } => {
                    classify_update(&method, &params, on_update);
                }
                Inbound::Request { id, method, params } => {
                    self.answer(id, &method, &params, ask)?;
                }
            }
        }
    }

    /// Answer a request from the agent. A permission request takes the caller's decision; anything else gets
    /// the standard refusal, because a request left unanswered hangs the turn that made it and an invented
    /// answer would be the sidecar deciding something it was not asked about.
    fn answer(
        &mut self,
        id: Value,
        method: &str,
        params: &Value,
        ask: &mut dyn FnMut(&Value, &[PermissionOption]) -> Decision,
    ) -> Result<(), AcpError> {
        if method != REQUEST_PERMISSION {
            return self.write_frame(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("this client does not serve {method}")},
            }));
        }
        let options = permission_options(params);
        let tool_call = params
            .get("toolCall")
            .cloned()
            .unwrap_or(Value::Object(serde_json::Map::new()));
        let chosen = pick(&options, ask(&tool_call, &options));
        let result = match chosen {
            Some(option_id) => json!({"outcome": {"outcome": "selected", "optionId": option_id}}),
            None => json!({"outcome": {"outcome": "cancelled"}}),
        };
        self.write_frame(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, AcpError> {
        let expected = self.send(method, params)?;
        match self.read()? {
            Inbound::Response { id, outcome } if id.as_i64() == Some(expected) => {
                outcome.map_err(|(code, message)| AcpError::AgentError { code, message })
            }
            Inbound::Response { id, .. } => Err(AcpError::OutOfOrder {
                expected,
                found: id,
            }),
            other => Err(AcpError::UnusableFrame {
                line: format!("{method} was still unanswered when {other:?} arrived"),
            }),
        }
    }

    fn send(&mut self, method: &str, params: Value) -> Result<i64, AcpError> {
        let id = self.next_id;
        self.next_id += 1;
        self.write_frame(&json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params,
        }))?;
        Ok(id)
    }

    fn write_frame(&mut self, frame: &Value) -> Result<(), AcpError> {
        serde_json::to_writer(&mut self.sink, frame)
            .map_err(|error| AcpError::Transport(error.to_string()))?;
        self.sink
            .write_all(b"\n")
            .map_err(|error| AcpError::Transport(error.to_string()))?;
        self.sink
            .flush()
            .map_err(|error| AcpError::Transport(error.to_string()))
    }

    fn read(&mut self) -> Result<Inbound, AcpError> {
        loop {
            let mut line = String::new();
            let filled = self
                .source
                .read_line(&mut line)
                .map_err(|error| AcpError::Transport(error.to_string()))?;
            if filled == 0 {
                return Err(AcpError::UnexpectedEof);
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            return classify(trimmed);
        }
    }
}

/// Sort one line into the role it plays. The distinction is JSON-RPC's own: a frame carrying a method is
/// something someone has to act on, and only a frame with an id and no method is an answer.
fn classify(line: &str) -> Result<Inbound, AcpError> {
    let unusable = || AcpError::UnusableFrame {
        line: line.to_string(),
    };
    let frame: Value = serde_json::from_str(line).map_err(|_| unusable())?;
    let frame = frame.as_object().ok_or_else(unusable)?;
    let method = frame
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_string);
    let id = frame.get("id").cloned();
    let params = frame
        .get("params")
        .cloned()
        .unwrap_or(Value::Object(serde_json::Map::new()));
    match (id, method) {
        (Some(id), Some(method)) => Ok(Inbound::Request { id, method, params }),
        (None, Some(method)) => Ok(Inbound::Notification { method, params }),
        (Some(id), None) => Ok(Inbound::Response {
            id,
            outcome: match frame.get("error").and_then(Value::as_object) {
                Some(error) => Err((
                    error.get("code").and_then(Value::as_i64).unwrap_or(0),
                    error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )),
                None => Ok(frame
                    .get("result")
                    .cloned()
                    .unwrap_or(Value::Object(serde_json::Map::new()))),
            },
        }),
        (None, None) => Err(unusable()),
    }
}

/// A progress line this build can sort is forwarded as what it is; one it cannot is reported by the name the
/// agent gave it. Nothing the agent sent is dropped, which is what lets a later read of a capture say what
/// was seen.
fn classify_update(method: &str, params: &Value, on_update: &mut dyn FnMut(Update)) {
    if method != SESSION_UPDATE {
        on_update(Update::Other {
            kind: method.to_string(),
        });
        return;
    }
    let update = match params.get("update") {
        Some(update) => update,
        None => {
            on_update(Update::Other {
                kind: "session/update carries no update".to_string(),
            });
            return;
        }
    };
    let classified = match text_at(update, &["sessionUpdate"]).as_str() {
        "agent_message_chunk" => Update::Message {
            text: chunk(update),
        },
        "agent_thought_chunk" => Update::Thought {
            text: chunk(update),
        },
        "tool_call" => Update::ToolCall {
            id: text_at(update, &["toolCallId"]),
            name: named(update),
            input: update
                .get("rawInput")
                .cloned()
                .unwrap_or(Value::Object(serde_json::Map::new())),
        },
        "tool_call_update" => Update::ToolUpdate {
            id: text_at(update, &["toolCallId"]),
            name: named(update),
            status: text_at(update, &["status"]),
            output: tool_output(update),
        },
        "session_info_update" => Update::Info {
            title: text_at(update, &["title"]),
        },
        "usage_update" => Update::Usage {
            used: number_at(update, "used"),
            size: number_at(update, "size"),
        },
        other => Update::Other {
            kind: other.to_string(),
        },
    };
    on_update(classified);
}

fn turn_outcome(result: Value) -> TurnOutcome {
    TurnOutcome {
        stop_reason: text_at(&result, &["stopReason"]),
        tokens: result
            .get("usage")
            .and_then(|usage| usage.get("totalTokens"))
            .and_then(Value::as_u64),
    }
}

/// Walk a path of object keys and read the string at the end. A missing step is an empty string: the field
/// was not reported, which a caller tells apart from a field reported empty only where that matters.
fn text_at(value: &Value, path: &[&str]) -> String {
    let mut cursor = value;
    for key in path {
        match cursor.get(*key) {
            Some(next) => cursor = next,
            None => return String::new(),
        }
    }
    cursor.as_str().unwrap_or_default().to_string()
}

fn number_at(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

/// A tool's name, which an update is not required to repeat.
fn named(update: &Value) -> Option<String> {
    update
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// The text of one `{content: {type: "text", text: ...}}` chunk.
fn chunk(update: &Value) -> String {
    update
        .get("content")
        .and_then(|content| content.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The text blocks of a tool's output joined in the order the agent listed them, or nothing when the update
/// carried no text at all.
fn tool_output(update: &Value) -> Option<String> {
    let blocks = update.get("content").and_then(Value::as_array)?;
    let text = blocks
        .iter()
        .filter_map(|block| {
            let inner = block.get("content").unwrap_or(block);
            inner.get("text").and_then(Value::as_str)
        })
        .collect::<Vec<&str>>()
        .join("");
    (!text.is_empty()).then_some(text)
}

fn config_options(result: &Value) -> Vec<ConfigOption> {
    read_list(result, "configOptions", |option| ConfigOption {
        id: text_at(option, &["id"]),
        current: text_at(option, &["currentValue"]),
    })
}

fn permission_options(params: &Value) -> Vec<PermissionOption> {
    read_list(params, "options", |option| PermissionOption {
        id: text_at(option, &["optionId"]),
        name: text_at(option, &["name"]),
        kind: text_at(option, &["kind"]),
    })
}

fn read_list<T>(value: &Value, key: &str, each: impl Fn(&Value) -> T) -> Vec<T> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().map(each).collect())
        .unwrap_or_default()
}

/// The option that honours `decision`, chosen from the list the agent sent. A pointed choice is answered by
/// its own id; otherwise `kind` is the honest signal and an id is the fallback, because an agent that offers
/// the right two buttons is not required to name their kinds the way another one does.
///
/// A decision whose button cannot be identified answers `None`, which becomes the cancellation outcome the
/// protocol already defines. Pressing an unidentifiable option instead would risk the opposite of what was
/// decided, and a refusal has a safe answer available: choosing nothing is itself an answer the agent
/// understands.
fn pick(options: &[PermissionOption], decision: Decision) -> Option<String> {
    if let Decision::Choose { option_id } = decision {
        return options
            .iter()
            .find(|option| option.id == option_id)
            .map(|option| option.id.clone());
    }
    let wanted = match decision {
        Decision::Allow => "allow",
        Decision::Deny => "reject",
        Decision::Choose { .. } => return None,
    };
    let exact = format!("{wanted}_once");
    options
        .iter()
        .find(|option| option.kind == exact)
        .or_else(|| {
            options
                .iter()
                .find(|option| option.kind.starts_with(wanted))
        })
        .or_else(|| options.iter().find(|option| option.id.contains(wanted)))
        .map(|option| option.id.clone())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::Path;

    use serde_json::json;

    use super::*;

    /// A connection whose agent end already knows what it will say. The frames below carry the field names a
    /// real session reported, so a transcript drives the same code a child does.
    fn connect(transcript: String) -> Client<Vec<u8>, Cursor<Vec<u8>>> {
        Client::new(Vec::new(), Cursor::new(transcript.into_bytes()))
    }

    fn written(conn: &Client<Vec<u8>, Cursor<Vec<u8>>>) -> String {
        String::from_utf8(conn.sink.clone()).expect("frames are utf-8")
    }

    /// One newline-terminated request, answer or message, as it would sit on the pipe.
    fn frame(body: Value) -> String {
        format!("{}\n", body)
    }

    fn answer(result: Value) -> String {
        frame(json!({"jsonrpc": "2.0", "id": 1, "result": result}))
    }

    fn progress(update: Value) -> String {
        frame(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": "ses_01", "update": update},
        }))
    }

    fn init_ok() -> String {
        answer(json!({
            "protocolVersion": 1,
            "agentCapabilities": {"loadSession": true},
            "authMethods": [{"id": "opencode-login", "name": "Login with opencode"}],
            "agentInfo": {"name": "OpenCode", "version": "2.5.1"},
        }))
    }

    fn deny() -> impl FnMut(&Value, &[PermissionOption]) -> Decision {
        |_, _| Decision::Deny
    }

    fn allow() -> impl FnMut(&Value, &[PermissionOption]) -> Decision {
        |_, _| Decision::Allow
    }

    fn ignoring() -> impl FnMut(Update) {
        |_| {}
    }

    #[test]
    fn the_handshake_offers_the_revision_this_build_speaks_and_no_file_access() {
        let mut conn = connect(init_ok());
        let report = conn.initialize().expect("the handshake answers");
        assert_eq!(
            written(&conn),
            concat!(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":"#,
                r#"{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false}}}}"#,
                "\n",
            ),
        );
        assert_eq!(report.protocol_version, Some(PROTOCOL_VERSION));
        assert_eq!(report.agent_name, "OpenCode");
        assert_eq!(report.agent_version, "2.5.1");
        assert_eq!(report.auth_methods, vec!["opencode-login".to_string()]);
    }

    #[test]
    fn an_agent_that_names_no_revision_is_read_as_absent_not_as_this_one() {
        let mut conn = connect(answer(json!({"agentInfo": {"name": "Other"}})));
        let report = conn.initialize().expect("the answer still arrives");
        assert_eq!(report.protocol_version, None);
        assert_eq!(report.auth_methods, Vec::<String>::new());
    }

    #[test]
    fn a_session_keeps_the_knobs_the_agent_reported_with_it() {
        let mut conn = connect(answer(json!({
            "sessionId": "ses_01",
            "configOptions": [
                {"id": "model", "type": "select", "currentValue": "opencode/deepseek-v4.1-flash-free"},
                {"id": "mode", "type": "select", "currentValue": "build"},
            ],
        })));
        let session = conn
            .new_session(Path::new("/work"))
            .expect("the session opens");
        assert_eq!(session.id, "ses_01");
        assert_eq!(
            session.config,
            vec![
                ConfigOption {
                    id: "model".to_string(),
                    current: "opencode/deepseek-v4.1-flash-free".to_string(),
                },
                ConfigOption {
                    id: "mode".to_string(),
                    current: "build".to_string(),
                },
            ],
        );
        let sent = written(&conn);
        assert!(sent.contains(r#""cwd":"/work""#), "{sent}");
        assert!(sent.contains(r#""mcpServers":[]"#), "{sent}");
    }

    #[test]
    fn a_turn_forwards_every_line_in_the_order_the_agent_sent_them() {
        let transcript = [
            progress(json!({
                "sessionUpdate": "agent_thought_chunk",
                "content": {"type": "text", "text": "đọc tệp"},
            })),
            progress(json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call_1",
                "name": "bash",
                "title": "ls",
                "kind": "execute",
                "status": "pending",
                "rawInput": {"command": "ls -1"},
            })),
            progress(json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call_1",
                "status": "completed",
                "content": [{"type": "content", "content": {"type": "text", "text": "docs\n"}}],
            })),
            progress(json!({
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "xong"},
            })),
            progress(json!({
                "sessionUpdate": "usage_update",
                "used": 5197,
                "size": 200000,
                "cost": {"amount": 0, "currency": "USD"},
            })),
            progress(json!({
                "sessionUpdate": "available_commands_update",
                "availableCommands": [{"name": "/init"}],
            })),
            answer(json!({
                "stopReason": "end_turn",
                "usage": {"inputTokens": 4479, "outputTokens": 121, "totalTokens": 10309},
            })),
        ]
        .concat();
        let mut conn = connect(transcript);
        let mut seen: Vec<Update> = Vec::new();
        let outcome = conn
            .prompt(
                "ses_01",
                "ls giùm tôi",
                &mut |update| seen.push(update),
                &mut deny(),
            )
            .expect("the turn closes");
        assert_eq!(
            seen,
            vec![
                Update::Thought {
                    text: "đọc tệp".to_string(),
                },
                Update::ToolCall {
                    id: "call_1".to_string(),
                    name: Some("bash".to_string()),
                    input: json!({"command": "ls -1"}),
                },
                Update::ToolUpdate {
                    id: "call_1".to_string(),
                    name: None,
                    status: "completed".to_string(),
                    output: Some("docs\n".to_string()),
                },
                Update::Message {
                    text: "xong".to_string(),
                },
                Update::Usage {
                    used: 5197,
                    size: 200_000,
                },
                Update::Other {
                    kind: "available_commands_update".to_string(),
                },
            ],
        );
        assert_eq!(
            outcome,
            TurnOutcome {
                stop_reason: "end_turn".to_string(),
                tokens: Some(10_309),
            },
        );
        let sent = written(&conn);
        assert!(
            sent.contains(r#""prompt":[{"type":"text","text":"ls giùm tôi"}]"#),
            "{sent}"
        );
    }

    #[test]
    fn a_turn_that_reported_no_usage_reports_nothing_rather_than_zero() {
        let mut conn = connect(answer(json!({"stopReason": "end_turn"})));
        let outcome = conn
            .prompt("ses_01", "im đi", &mut ignoring(), &mut deny())
            .expect("the turn closes");
        assert_eq!(outcome.tokens, None);
    }

    #[test]
    fn a_permission_answer_names_only_a_button_the_agent_offered() {
        for (decision, expected) in [
            (Decision::Allow, "opt_proceed"),
            (Decision::Deny, "opt_reject"),
        ] {
            let transcript = [
                frame(json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "ses_01",
                        "toolCall": {"toolCallId": "call_9", "title": "rm target", "kind": "execute"},
                        "options": [
                            {"optionId": "opt_proceed", "name": "Allow once", "kind": "allow_once"},
                            {"optionId": "opt_reject", "name": "Reject", "kind": "reject_once"},
                        ],
                    },
                })),
                answer(json!({"stopReason": "end_turn"})),
            ]
            .concat();
            let mut conn = connect(transcript);
            let mut asked = Vec::new();
            let outcome = conn
                .prompt(
                    "ses_01",
                    "dọn build",
                    &mut ignoring(),
                    &mut |tool_call, options| {
                        asked.push((
                            tool_call
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            options.iter().map(|option| option.id.clone()).collect(),
                        ));
                        decision.clone()
                    },
                )
                .expect("the turn closes once the request is answered");
            assert_eq!(outcome.stop_reason, "end_turn");
            assert_eq!(
                asked,
                vec![(
                    "rm target".to_string(),
                    vec!["opt_proceed".to_string(), "opt_reject".to_string()],
                )],
            );
            let sent = written(&conn);
            assert!(
                sent.contains(&format!(
                    r#"{{"jsonrpc":"2.0","id":1,"result":{{"outcome":{{"outcome":"selected","optionId":"{expected}"}}}}}}"#
                )),
                "{sent}"
            );
        }
    }

    #[test]
    fn a_button_the_operator_pointed_at_is_the_button_the_agent_is_answered_with() {
        let transcript = [
            frame(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "session/request_permission",
                "params": {
                    "sessionId": "ses_01",
                    "toolCall": {"toolCallId": "call_9", "title": "rm target", "kind": "execute"},
                    "options": [
                        {"optionId": "opt_always", "name": "Allow always", "kind": "allow_always"},
                        {"optionId": "opt_proceed", "name": "Allow once", "kind": "allow_once"},
                        {"optionId": "opt_reject", "name": "Reject", "kind": "reject_once"},
                    ],
                },
            })),
            answer(json!({"stopReason": "end_turn"})),
        ]
        .concat();
        let mut conn = connect(transcript);
        conn.prompt("ses_01", "dọn build", &mut ignoring(), &mut |_, _| {
            Decision::Choose {
                option_id: "opt_proceed".to_string(),
            }
        })
        .expect("the turn closes once the request is answered");
        let sent = written(&conn);
        assert!(
            sent.contains(r#""optionId":"opt_proceed""#),
            "the pointed button was replaced: {sent}"
        );
        assert!(
            !sent.contains("opt_always"),
            "a once answer widened into the always button: {sent}"
        );
    }

    #[test]
    fn a_pointed_button_the_agent_never_listed_answers_cancelled() {
        let transcript = [
            frame(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "session/request_permission",
                "params": {
                    "sessionId": "ses_01",
                    "options": [{"optionId": "opt_proceed", "name": "Once", "kind": "allow_once"}],
                },
            })),
            answer(json!({"stopReason": "cancelled"})),
        ]
        .concat();
        let mut conn = connect(transcript);
        conn.prompt("ses_01", "làm gì đó", &mut ignoring(), &mut |_, _| {
            Decision::Choose {
                option_id: "opt_always".to_string(),
            }
        })
        .expect("an unknown button is still an answer");
        let sent = written(&conn);
        assert!(
            sent.contains(r#""outcome":"cancelled""#),
            "an id the agent did not offer was treated as a grant: {sent}"
        );
    }

    #[test]
    fn a_permission_answer_with_no_honourable_button_cancels_instead_of_choosing() {
        let answer_line = answer(json!({"stopReason": "cancelled"}));
        for options in [
            json!([]),
            json!([{"optionId": "weird", "name": "Hmm", "kind": "other"}]),
        ] {
            let transcript = [
                frame(json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "session/request_permission",
                    "params": {"sessionId": "ses_01", "options": options},
                })),
                answer_line.clone(),
            ]
            .concat();
            let mut conn = connect(transcript);
            conn.prompt("ses_01", "làm gì đó", &mut ignoring(), &mut allow())
                .expect("a cancelled request still closes the turn");
            let sent = written(&conn);
            assert!(
                sent.contains(r#""outcome":"cancelled""#),
                "an allow that cannot tell which button is yes must press none: {sent}"
            );
        }
    }

    #[test]
    fn a_request_this_client_does_not_serve_is_refused_instead_of_left_hanging() {
        let transcript = [
            frame(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "fs/read_text_file",
                "params": {"path": "docs/x"},
            })),
            answer(json!({"stopReason": "end_turn"})),
        ]
        .concat();
        let mut conn = connect(transcript);
        let outcome = conn
            .prompt("ses_01", "đọc cho tôi", &mut ignoring(), &mut deny())
            .expect("the turn closes after the refusal");
        assert_eq!(outcome.stop_reason, "end_turn");
        let sent = written(&conn);
        assert!(sent.contains(r#""code":-32601"#), "{sent}");
        assert!(sent.contains("fs/read_text_file"), "{sent}");
    }

    #[test]
    fn an_answer_for_a_request_nobody_is_waiting_on_stops_the_stream() {
        let mut conn = connect(frame(
            json!({"jsonrpc": "2.0", "id": 7, "result": {"stopReason": "end_turn"}}),
        ));
        let error = conn
            .prompt("ses_01", "sai lượt rồi", &mut ignoring(), &mut deny())
            .expect_err("a stray answer may not close a turn");
        assert_eq!(
            error,
            AcpError::OutOfOrder {
                expected: 1,
                found: json!(7),
            }
        );
        assert_eq!(
            error.to_string(),
            "an answer came for 7 while request 1 was still outstanding"
        );
    }

    #[test]
    fn a_child_that_closes_its_output_mid_turn_says_so_rather_than_end_turn() {
        let mut conn = connect(progress(json!({
            "sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": "nửa câu"},
        })));
        let error = conn
            .prompt("ses_01", "nói tiếp đi", &mut ignoring(), &mut deny())
            .expect_err("an unfinished turn is not a finished one");
        assert_eq!(error, AcpError::UnexpectedEof);
    }

    #[test]
    fn a_line_that_is_neither_answer_nor_request_ends_the_call() {
        for line in ["hello", "{}", r#"["jsonrpc"]"#] {
            let mut conn = connect(line.to_string());
            let error = conn.initialize().expect_err("the frame is not usable");
            assert_eq!(
                error,
                AcpError::UnusableFrame {
                    line: line.to_string(),
                },
            );
        }
    }

    #[test]
    fn an_error_object_comes_back_as_the_agents_own_refusal() {
        let mut conn = connect(frame(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": {"code": -32603, "message": "not signed in"},
        })));
        let error = conn.initialize().expect_err("the agent refused");
        assert_eq!(
            error,
            AcpError::AgentError {
                code: -32603,
                message: "not signed in".to_string(),
            }
        );
        assert_eq!(
            error.to_string(),
            "the agent refused with code -32603: not signed in"
        );
    }

    #[test]
    fn progress_before_a_handshake_answer_is_a_finding_not_a_skip() {
        let transcript = [
            progress(json!({"sessionUpdate": "agent_message_chunk"})),
            init_ok(),
        ]
        .concat();
        let mut conn = connect(transcript);
        let error = conn.initialize().expect_err("the order is wrong");
        let AcpError::UnusableFrame { line } = error else {
            panic!("a message ahead of an answer must be a finding: {error}");
        };
        assert!(line.contains("initialize"), "{line}");
    }

    #[test]
    fn an_update_this_build_has_no_event_for_is_named_not_dropped() {
        let mut seen: Vec<Update> = Vec::new();
        classify_update("window/log", &json!({}), &mut |update| seen.push(update));
        classify_update(
            SESSION_UPDATE,
            &json!({"sessionId": "ses_01"}),
            &mut |update| seen.push(update),
        );
        classify_update(
            SESSION_UPDATE,
            &json!({"update": {"sessionUpdate": "plan", "entries": []}}),
            &mut |update| seen.push(update),
        );
        assert_eq!(
            seen,
            vec![
                Update::Other {
                    kind: "window/log".to_string(),
                },
                Update::Other {
                    kind: "session/update carries no update".to_string(),
                },
                Update::Other {
                    kind: "plan".to_string(),
                },
            ],
        );
    }

    #[test]
    fn a_tool_update_reports_no_output_rather_than_an_empty_one() {
        let mut seen: Vec<Update> = Vec::new();
        classify_update(
            SESSION_UPDATE,
            &json!({"update": {"sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "in_progress", "content": []}}),
            &mut |update| seen.push(update),
        );
        assert_eq!(
            seen,
            vec![Update::ToolUpdate {
                id: "c".to_string(),
                name: None,
                status: "in_progress".to_string(),
                output: None,
            }],
        );
    }

    #[test]
    fn tool_output_joins_the_blocks_the_agent_listed_in_order() {
        let blocks = json!({"content": [
            {"type": "content", "content": {"type": "text", "text": "một "}},
            {"type": "content", "content": {"type": "text", "text": "hai"}},
        ]});
        assert_eq!(tool_output(&blocks).as_deref(), Some("một hai"));
        let plain = json!({"content": [{"type": "text", "text": "trần"}]});
        assert_eq!(tool_output(&plain).as_deref(), Some("trần"));
        assert_eq!(tool_output(&json!({})), None);
    }

    #[test]
    fn a_declared_kind_beats_a_lookalike_id() {
        let options = vec![
            PermissionOption {
                id: "always".to_string(),
                name: "Always".to_string(),
                kind: "allow_always".to_string(),
            },
            PermissionOption {
                id: "strange".to_string(),
                name: "Once".to_string(),
                kind: "allow_once".to_string(),
            },
            PermissionOption {
                id: "reject_on_this".to_string(),
                name: "No".to_string(),
                kind: "reject_once".to_string(),
            },
        ];
        assert_eq!(pick(&options, Decision::Allow).as_deref(), Some("strange"));
        assert_eq!(
            pick(&options, Decision::Deny).as_deref(),
            Some("reject_on_this")
        );
    }

    #[test]
    fn an_id_is_the_fallback_only_when_no_kind_says_which_button_it_is() {
        let unkinded = vec![
            PermissionOption {
                id: "allow_1".to_string(),
                name: "Yes".to_string(),
                kind: String::new(),
            },
            PermissionOption {
                id: "no_1".to_string(),
                name: "No".to_string(),
                kind: String::new(),
            },
        ];
        assert_eq!(pick(&unkinded, Decision::Allow).as_deref(), Some("allow_1"));
        assert_eq!(
            pick(&unkinded, Decision::Deny),
            None,
            "a reject that cannot be identified must not press a button that could be the yes"
        );
        let silent = vec![PermissionOption {
            id: "weird".to_string(),
            name: "Hmm".to_string(),
            kind: String::new(),
        }];
        assert_eq!(
            pick(&silent, Decision::Allow),
            None,
            "a yes that cannot be identified must not press the only button it sees"
        );
        assert_eq!(pick(&[], Decision::Deny), None);
    }
}
