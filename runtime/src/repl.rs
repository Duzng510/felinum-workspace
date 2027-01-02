//! The REPL: the same session a parent process drives, read by a person.
//!
//! Two lines carry the contract this row is about. `ready · …` says which driver answered, on which protocol
//! revision, under which session — and a driver that answered with a different revision gets a `refused · …`
//! line instead, before a prompt is ever sent. Both strings are pinned in the contract file, because an
//! operator reading them is the only way a version drift is noticed at all.

use std::io::{self, BufRead, Write};

use protocol::{Event, LogLevel, Outcome, ToolStatus, Verdict};
use serde_json::Value;

use crate::acp::{Decision, InitReport, PROTOCOL_VERSION, PermissionOption, Session};
use crate::serve::OpenError;

/// The words a turn end is printed with. A cancelled turn and a failed one look the same in a terminal if
/// nothing says which happened, and the difference is whether the operator retries or goes to look.
pub fn outcome_word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Completed => "xong",
        Outcome::Failed => "lỗi",
        Outcome::Cancelled => "đã hủy",
    }
}

fn status_word(status: ToolStatus) -> &'static str {
    match status {
        ToolStatus::Completed => "xong",
        ToolStatus::Failed => "lỗi",
        ToolStatus::Interrupted => "bị cắt",
    }
}

/// The Vietnamese word for a recorded handoff verdict. The wire name stays the fact; this is only what
/// the operator reads beside it.
pub fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::ApprovedRevision => "đã duyệt",
        Verdict::Denied => "từ chối",
        Verdict::Blocked => "bị chặn",
        Verdict::VoidRevision => "hết hiệu lực",
        Verdict::OutsideScope => "ngoài phạm vi",
        Verdict::Undecided => "chưa quyết",
        Verdict::EnvNotGranted => "không cấp biến môi trường",
    }
}

/// The line an operator reads before typing anything: the driver that answered, the revision it agreed to,
/// the session it opened, and the settings it came up with. Names come from the driver's own report, and a
/// driver that announced nothing gets that segment left out rather than a placeholder to misread.
pub fn ready_line(report: &InitReport, session: &Session) -> String {
    let agent = if report.agent_version.is_empty() {
        report.agent_name.clone()
    } else if report.agent_name.is_empty() {
        report.agent_version.clone()
    } else {
        format!("{} {}", report.agent_name, report.agent_version)
    };
    let agreed = match report.protocol_version {
        Some(version) => format!("acp/{version}"),
        None => "acp/?".to_string(),
    };
    let mut parts = vec!["ready".to_string()];
    if !agent.is_empty() {
        parts.push(agent);
    }
    parts.push(agreed);
    parts.push(format!("hồ sơ {}", session.id));
    for option in &session.config {
        parts.push(format!("{}={}", option.id, option.current));
    }
    parts.join(" · ")
}

/// The line that says a session was not opened, in the two forms the wire can produce: a revision that is
/// simply another one, and no revision named at all.
pub fn refusal_line(error: &OpenError) -> String {
    match error {
        OpenError::Refused { agent, found } => {
            let agent = if agent.is_empty() {
                "trình không tên"
            } else {
                agent.as_str()
            };
            match found {
                Some(version) => format!(
                    "refused · {agent} trả về acp/{version}, bản này nói acp/{PROTOCOL_VERSION} — không gửi prompt nào"
                ),
                None => {
                    format!(
                        "refused · {agent} không nói phiên bản giao thức — không gửi prompt nào"
                    )
                }
            }
        }
        other => format!("refused · {other} — không gửi prompt nào"),
    }
}

/// Ask the person about one permission request, listing the buttons the agent itself offered in the order it
/// sent them. The numbers below are what `decide` reads back, so a request whose list is empty has to say so
/// rather than present a question that cannot be answered.
pub fn question(call: &Value, options: &[PermissionOption]) -> String {
    let title = call
        .get("title")
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
        .unwrap_or("(lệnh không tên)");
    let mut lines = vec![format!("cần phê duyệt: {title}")];
    if options.is_empty() {
        lines.push("  trình này không đưa ra lựa chọn nào — câu trả lời sẽ là hủy".to_string());
        return lines.join("\n");
    }
    for (index, option) in options.iter().enumerate() {
        let name = if option.name.is_empty() {
            option.kind.as_str()
        } else {
            option.name.as_str()
        };
        lines.push(format!("  {}. {}", index + 1, name));
    }
    lines.push("  chọn số, y để cho phép một lần, n để từ chối (Enter = từ chối)".to_string());
    lines.join("\n")
}

/// Read the answer. A number selects the button at that position in the agent's own list, which is the only
/// way a choice stays narrower than the default: `Allow` picks the agent's allow button, and an agent that
/// lists "always" first would otherwise answer a once-decision with an always-grant.
pub fn decide(answer: &str, options: &[PermissionOption]) -> Decision {
    let answer = answer.trim();
    if answer.is_empty() || answer.eq_ignore_ascii_case("n") {
        return Decision::Deny;
    }
    if answer.eq_ignore_ascii_case("y") {
        return Decision::Allow;
    }
    match answer.parse::<usize>() {
        Ok(number) if (1..=options.len()).contains(&number) => Decision::Choose {
            option_id: options[number - 1].id.clone(),
        },
        _ => Decision::Deny,
    }
}

/// The one line a frame is worth in a terminal, or `None` when the frame is one the person does not need
/// told twice.
pub fn line_for(event: &Event) -> Option<String> {
    match event {
        Event::StreamOpen { .. } => None,
        Event::TurnStarted { .. } => None,
        Event::ToolCall { tool, args, .. } => {
            let args = compact(args);
            Some(if args.is_empty() {
                format!("· đang chạy {tool}")
            } else {
                format!("· đang chạy {tool} {args}")
            })
        }
        Event::ToolResult {
            tool,
            status,
            summary,
            ..
        } => Some(format!(
            "· {tool}: {}{}",
            status_word(*status),
            if summary.is_empty() {
                String::new()
            } else {
                format!(" — {}", summarize(summary))
            }
        )),
        Event::HandoffDecision {
            card_id, verdict, ..
        } => Some(format!("· bàn giao {card_id}: {}", verdict_word(*verdict))),
        Event::Log { level, message, .. } => Some(match level {
            LogLevel::Info => format!("· {message}"),
            LogLevel::Warn => format!("! {message}"),
            LogLevel::Error => format!("!! {message}"),
        }),
        Event::TextDelta { .. } => None,
        Event::TurnFinished {
            outcome, timing, ..
        } => {
            let mut parts = vec![outcome_word(*outcome).to_string()];
            if let Some(seconds) = timing.seconds {
                parts.push(format!("{seconds}s"));
            }
            if let Some(tokens) = timing.tokens {
                parts.push(format!("{tokens} token"));
            }
            if let Some(credits) = timing.credits {
                parts.push(format!("{credits} credit"));
            }
            Some(format!("— {}", parts.join(" · ")))
        }
        Event::StreamClosed { outcome } => {
            Some(format!("— luồng đóng: {}", outcome_word(*outcome)))
        }
    }
}

/// One line of whatever the agent reported, cut short: a tool that dumped a file should not scroll the
/// operator's own prompt off the screen.
fn summarize(text: &str) -> String {
    const KEEP: usize = 120;
    let flat = text.replace('\n', " ");
    if flat.chars().count() <= KEEP {
        return flat;
    }
    let head: String = flat.chars().take(KEEP).collect();
    format!("{head}…")
}

fn compact(args: &Value) -> String {
    match args {
        Value::Null => String::new(),
        Value::Object(map) if map.is_empty() => String::new(),
        other => summarize(&other.to_string()),
    }
}

/// Write a session out as a person reads it. A streamed answer lands as it arrives, and any other frame
/// starts on its own line, so a tool step is never glued to the middle of a sentence.
pub struct Printer<W: Write> {
    out: W,
    mid_line: bool,
}

impl<W: Write> Printer<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            mid_line: false,
        }
    }

    pub fn event(&mut self, event: &Event) -> io::Result<()> {
        if let Event::TextDelta { text, .. } = event {
            if !text.is_empty() {
                self.out.write_all(text.as_bytes())?;
                // A chunk with no newline is what a line-buffered terminal holds back.
                self.out.flush()?;
                self.mid_line = true;
            }
            return Ok(());
        }
        let Some(line) = line_for(event) else {
            return Ok(());
        };
        self.break_line()?;
        writeln!(self.out, "{line}")
    }

    /// Finish a line that is still open — used before a prompt is asked so a question never shares a line
    /// with an answer.
    pub fn break_line(&mut self) -> io::Result<()> {
        if self.mid_line {
            writeln!(self.out)?;
            self.mid_line = false;
        }
        Ok(())
    }

    pub fn into_inner(self) -> W {
        self.out
    }
}

/// Read prompts, run one turn per line, until the input ends.
///
/// `turn` owns the session; this loop only owns the keyboard. A turn that fails reports through the frames it
/// already emitted, so the loop keeps going: a driver that died on one prompt is a fact the operator reads,
/// not a reason to lose the terminal.
pub fn run(
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    turn: &mut dyn FnMut(&str, crate::Emit<'_>) -> Result<Outcome, String>,
) -> io::Result<()> {
    let mut printer = Printer::new(&mut *writer);
    let mut failed: Option<io::Error> = None;
    loop {
        printer.break_line()?;
        write!(printer.out, "> ")?;
        printer.out.flush()?;
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if matches!(text, "/quit" | "/exit" | ":q") {
            printer.break_line()?;
            writeln!(printer.out, "— tạm biệt")?;
            break;
        }
        let mut spoke = false;
        let mut emit = |event: &Event| {
            spoke = true;
            if let Err(error) = printer.event(event) {
                failed.get_or_insert(error);
            }
        };
        let result = turn(text, &mut emit);
        printer.break_line()?;
        if let Some(error) = failed.take() {
            return Err(error);
        }
        // A turn that failed usually says so in a frame of its own. The loop only speaks when nothing
        // arrived, so an operator reading the terminal never sees the same failure twice.
        if let Err(message) = result
            && !spoke
        {
            writeln!(printer.out, "!! {message}")?;
        }
    }
    printer.out.flush()
}

/// Ask a person, on their own two pipes. The question goes out the error stream so it is read even when the
/// answer stream is redirected, and the reply comes off the same input the prompts do. Nothing is approved by
/// default: a reader that ends, or an answer this function cannot place on a button, is a refusal.
pub fn ask<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    call: &Value,
    options: &[PermissionOption],
) -> io::Result<Decision> {
    writeln!(writer, "{}", question(call, options))?;
    writer.flush()?;
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(Decision::Deny);
    }
    Ok(decide(&line, options))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use protocol::{SCHEMA_VERSION, Timing};

    use super::*;
    use crate::acp::ConfigOption;

    fn report() -> InitReport {
        InitReport {
            protocol_version: Some(PROTOCOL_VERSION),
            agent_name: "OpenCode".to_string(),
            agent_version: "2.5.1".to_string(),
            auth_methods: vec!["opencode-login".to_string()],
        }
    }

    fn session() -> Session {
        Session {
            id: "ses_01ABC".to_string(),
            config: vec![
                ConfigOption {
                    id: "model".to_string(),
                    current: "opencode/cheap-free".to_string(),
                },
                ConfigOption {
                    id: "mode".to_string(),
                    current: "build".to_string(),
                },
            ],
        }
    }

    fn options() -> Vec<PermissionOption> {
        ["allow_always", "allow_once", "reject_once"]
            .iter()
            .enumerate()
            .map(|(index, kind)| PermissionOption {
                id: format!("opt_{}", index + 1),
                name: kind.to_string(),
                kind: kind.to_string(),
            })
            .collect()
    }

    fn call() -> Value {
        serde_json::json!({"toolCallId": "call_9", "title": "rm target"})
    }

    #[test]
    fn the_ready_line_says_who_answered_on_which_revision_under_which_session() {
        assert_eq!(
            ready_line(&report(), &session()),
            "ready · OpenCode 2.5.1 · acp/1 · hồ sơ ses_01ABC · model=opencode/cheap-free · mode=build"
        );
    }

    #[test]
    fn the_ready_line_carries_the_names_the_driver_reported_and_no_path() {
        let line = ready_line(&report(), &session());
        assert!(
            !line.contains("home"),
            "a machine path reached the line: {line}"
        );
        let bare = InitReport {
            protocol_version: None,
            agent_name: "Mute".to_string(),
            agent_version: String::new(),
            auth_methods: Vec::new(),
        };
        assert_eq!(
            ready_line(
                &bare,
                &Session {
                    id: "s".to_string(),
                    config: Vec::new()
                }
            ),
            "ready · Mute · acp/? · hồ sơ s",
            "a driver that reported nothing must not be shown a made-up value"
        );
    }

    #[test]
    fn a_driver_that_announced_neither_name_nor_version_leaves_no_hollow_segment() {
        let silent = InitReport {
            protocol_version: Some(PROTOCOL_VERSION),
            agent_name: String::new(),
            agent_version: String::new(),
            auth_methods: Vec::new(),
        };
        assert_eq!(
            ready_line(
                &silent,
                &Session {
                    id: "s".to_string(),
                    config: Vec::new()
                }
            ),
            "ready · acp/1 · hồ sơ s",
            "an empty announcement must not widen into a gap the operator reads as a name"
        );
    }

    #[test]
    fn a_mismatched_revision_is_refused_in_words_the_operator_can_act_on() {
        let wrong = refusal_line(&OpenError::Refused {
            agent: "OpenCode".to_string(),
            found: Some(9),
        });
        assert_eq!(
            wrong,
            "refused · OpenCode trả về acp/9, bản này nói acp/1 — không gửi prompt nào"
        );
        let silent = refusal_line(&OpenError::Refused {
            agent: "Mystery".to_string(),
            found: None,
        });
        assert_eq!(
            silent, "refused · Mystery không nói phiên bản giao thức — không gửi prompt nào",
            "a refusal that names no version is a different sentence to read"
        );
        assert!(
            wrong.contains("acp/1"),
            "the refusal does not say which revision this build speaks: {wrong}"
        );
    }

    #[test]
    fn a_refusal_from_an_unnamed_driver_still_reads_as_a_sentence() {
        let line = refusal_line(&OpenError::Refused {
            agent: String::new(),
            found: Some(9),
        });
        assert_eq!(
            line,
            "refused · trình không tên trả về acp/9, bản này nói acp/1 — không gửi prompt nào",
            "the refusal is the only record that a session was declined; a hole where the name goes reads as a bug"
        );
        let quiet = refusal_line(&OpenError::Refused {
            agent: String::new(),
            found: None,
        });
        assert_eq!(
            quiet,
            "refused · trình không tên không nói phiên bản giao thức — không gửi prompt nào"
        );
    }

    #[test]
    fn a_driver_that_never_started_is_still_refused_out_loud() {
        assert_eq!(
            refusal_line(&OpenError::Start("permission denied".to_string())),
            "refused · the driver would not start: permission denied — không gửi prompt nào"
        );
    }

    #[test]
    fn the_question_lists_the_buttons_in_the_order_the_agent_sent_them() {
        let asked = question(&call(), &options());
        assert!(asked.starts_with("cần phê duyệt: rm target"), "{asked}");
        let lines: Vec<&str> = asked.lines().collect();
        assert_eq!(lines[1], "  1. allow_always");
        assert_eq!(lines[2], "  2. allow_once");
        assert_eq!(lines[3], "  3. reject_once");
        assert!(lines[4].starts_with("  chọn số"), "{asked}");
    }

    #[test]
    fn a_request_with_no_buttons_says_so_instead_of_asking_an_unanswerable_question() {
        let asked = question(&call(), &[]);
        assert!(asked.contains("không đưa ra lựa chọn nào"), "{asked}");
        assert_eq!(decide("1", &[]), Decision::Deny);
    }

    #[test]
    fn an_answer_selects_the_button_it_was_numbered_as() {
        let offered = options();
        assert_eq!(
            decide("2", &offered),
            Decision::Choose {
                option_id: offered[1].id.clone()
            }
        );
        assert_eq!(
            decide(" 3 \n", &offered),
            Decision::Choose {
                option_id: offered[2].id.clone()
            },
            "the number the operator typed selects that button, newlines and all"
        );
        assert_eq!(decide("", &offered), Decision::Deny);
        assert_eq!(decide("n", &offered), Decision::Deny);
        assert_eq!(decide("Y", &offered), Decision::Allow);
        assert_eq!(
            decide("9", &offered),
            Decision::Deny,
            "a number past the list must not select anything"
        );
        assert_eq!(decide("maybe", &offered), Decision::Deny);
    }

    #[test]
    fn a_frame_becomes_the_line_the_operator_needs_and_the_rest_stay_quiet() {
        assert_eq!(
            line_for(&Event::ToolCall {
                turn_id: "t-1".to_string(),
                call_id: "c-1".to_string(),
                tool: "bash".to_string(),
                args: serde_json::json!({"command": "ls -1"}),
            }),
            Some(r#"· đang chạy bash {"command":"ls -1"}"#.to_string())
        );
        assert_eq!(
            line_for(&Event::ToolResult {
                turn_id: "t-1".to_string(),
                call_id: "c-1".to_string(),
                tool: "bash".to_string(),
                status: ToolStatus::Interrupted,
                summary: String::new(),
            }),
            Some("· bash: bị cắt".to_string())
        );
        assert_eq!(
            line_for(&Event::Log {
                turn_id: None,
                level: LogLevel::Warn,
                message: "rate limit close".to_string(),
            }),
            Some("! rate limit close".to_string())
        );
        assert_eq!(
            line_for(&Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Cancelled,
                timing: Timing {
                    seconds: Some(4),
                    tokens: Some(90),
                    credits: None,
                },
            }),
            Some("— đã hủy · 4s · 90 token".to_string())
        );
        assert_eq!(
            line_for(&Event::StreamClosed {
                outcome: Outcome::Failed
            }),
            Some("— luồng đóng: lỗi".to_string())
        );
        assert_eq!(
            line_for(&Event::HandoffDecision {
                turn_id: None,
                card_id: "card-u4".to_string(),
                unit_id: "u4".to_string(),
                plan_revision: "sha256:51195bab".to_string(),
                verdict: Verdict::EnvNotGranted,
            }),
            Some("· bàn giao card-u4: không cấp biến môi trường".to_string())
        );
        assert_eq!(
            line_for(&Event::TextDelta {
                turn_id: "t-1".to_string(),
                text: "xin".to_string(),
            }),
            None,
            "streamed text is written as it arrives, not once more here"
        );
        assert_eq!(
            line_for(&Event::StreamOpen {
                schema_version: SCHEMA_VERSION,
                workspace: "scratch".to_string(),
                backend: "opencode".to_string(),
            }),
            None,
            "the ready line already said which driver answered"
        );
    }

    #[test]
    fn a_long_tool_report_is_cut_instead_of_scrolling_the_prompt_away() {
        let line = line_for(&Event::ToolResult {
            turn_id: "t-1".to_string(),
            call_id: "c-1".to_string(),
            tool: "bash".to_string(),
            status: ToolStatus::Completed,
            summary: "n".repeat(400),
        })
        .expect("a result is always worth a line");
        assert!(line.chars().count() < 160, "the summary ran on: {line}");
        assert!(line.ends_with('…'), "the cut is not marked: {line}");
    }

    #[test]
    fn an_answer_streams_and_a_step_starts_on_its_own_line() {
        let mut written = Vec::new();
        {
            let mut printer = Printer::new(&mut written);
            printer
                .event(&Event::TextDelta {
                    turn_id: "t-1".to_string(),
                    text: "xin ".to_string(),
                })
                .expect("the answer streams");
            printer
                .event(&Event::TextDelta {
                    turn_id: "t-1".to_string(),
                    text: "chào".to_string(),
                })
                .expect("the answer keeps streaming");
            printer
                .event(&Event::ToolCall {
                    turn_id: "t-1".to_string(),
                    call_id: "c-1".to_string(),
                    tool: "bash".to_string(),
                    args: Value::Null,
                })
                .expect("a step prints");
            printer
                .event(&Event::TurnStarted {
                    turn_id: "t-1".to_string(),
                })
                .expect("a frame with nothing to say stays silent");
            printer
                .event(&Event::TurnFinished {
                    turn_id: "t-1".to_string(),
                    outcome: Outcome::Completed,
                    timing: Timing {
                        seconds: None,
                        tokens: None,
                        credits: None,
                    },
                })
                .expect("the end prints");
        }
        assert_eq!(
            String::from_utf8(written).expect("lines are utf-8"),
            "xin chào\n· đang chạy bash\n— xong\n"
        );
    }

    #[test]
    fn the_loop_reads_a_prompt_per_line_and_ends_on_input_or_an_exit_word() {
        let mut written = Vec::new();
        let mut spent = Vec::new();
        run(
            &mut "một\n\n/hai\nhai\n/quit\nbỏ lại\n".as_bytes(),
            &mut written,
            &mut |text, emit| {
                spent.push(text.to_string());
                emit(&Event::TextDelta {
                    turn_id: "t".to_string(),
                    text: format!("đáp: {text}"),
                });
                Ok(Outcome::Completed)
            },
        )
        .expect("the loop runs");
        assert_eq!(spent, ["một", "/hai", "hai"]);
        let read = String::from_utf8(written).expect("the transcript is utf-8");
        // The marker belongs to the line a real terminal's own echo already moved past, so it is trimmed
        // here rather than asserted as part of what each answer says.
        let said: Vec<&str> = read
            .lines()
            .map(|line| line.trim_start_matches("> ").trim())
            .filter(|line| !line.is_empty())
            .collect();
        assert_eq!(said.first(), Some(&"đáp: một"), "{read}");
        assert_eq!(
            said.last(),
            Some(&"— tạm biệt"),
            "an exit word ended the loop without saying so: {read}"
        );
        assert!(
            !read.contains("bỏ lại"),
            "a prompt after the exit word was still run: {read}"
        );
    }

    #[test]
    fn a_turn_that_dies_is_said_once_and_the_terminal_survives_it() {
        let mut written = Vec::new();
        let mut calls = 0;
        run(
            &mut "im lặng
kể lại
đi tiếp
"
            .as_bytes(),
            &mut written,
            &mut |text, emit| {
                calls += 1;
                match calls {
                    1 => Err("trình này chết mà không nói gì".to_string()),
                    2 => {
                        emit(&Event::Log {
                            turn_id: None,
                            level: LogLevel::Error,
                            message: "the driver closed its output".to_string(),
                        });
                        Err("trình này đã dừng giữa câu trả lời".to_string())
                    }
                    _ => {
                        emit(&Event::TextDelta {
                            turn_id: "t-3".to_string(),
                            text: format!("đáp: {text}"),
                        });
                        Ok(Outcome::Completed)
                    }
                }
            },
        )
        .expect("the loop keeps going");
        let read = String::from_utf8(written).expect("the transcript is utf-8");
        assert!(
            read.contains("!! trình này chết mà không nói gì"),
            "a turn that left nothing to read went unreported: {read}"
        );
        assert!(
            read.contains("!! the driver closed its output"),
            "a turn's own failure frame was lost: {read}"
        );
        assert!(
            !read.contains("đã dừng giữa câu trả lời"),
            "the loop repeated what the turn had already said: {read}"
        );
        assert!(
            read.contains("đáp: đi tiếp"),
            "the next prompt was lost: {read}"
        );
    }

    #[test]
    fn a_terminal_that_stopped_reading_ends_the_loop() {
        let mut written = ClosedPipe::default();
        let error = run(
            &mut "đi\nlàm nữa\n".as_bytes(),
            &mut written,
            &mut |_text, emit| {
                emit(&Event::TextDelta {
                    turn_id: "t-1".to_string(),
                    text: "xin".to_string(),
                });
                Ok(Outcome::Completed)
            },
        )
        .expect_err("nobody is reading");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(
            written.attempts, 1,
            "a second prompt was read off a dead pipe"
        );
    }

    #[test]
    fn a_question_is_asked_on_the_error_stream_and_an_end_of_input_refuses() {
        let mut answers = std::io::Cursor::new(b"2\n".to_vec());
        let mut asked = Vec::new();
        let offered = options();
        let chosen = ask(&mut answers, &mut asked, &call(), &offered).expect("an answer was read");
        assert_eq!(
            chosen,
            Decision::Choose {
                option_id: offered[1].id.clone()
            }
        );
        let read = String::from_utf8(asked).expect("the question is text");
        let lines: Vec<&str> = read.lines().collect();
        assert_eq!(lines.first(), Some(&"cần phê duyệt: rm target"), "{read}");
        assert_eq!(lines[1], "  1. allow_always", "{read}");
        assert_eq!(lines[3], "  3. reject_once", "{read}");
        assert_eq!(lines.len(), 5, "the question grew a line: {read}");

        let mut gone = std::io::Cursor::new(Vec::new());
        assert_eq!(
            ask(&mut gone, &mut Vec::new(), &call(), &offered)
                .expect("no answer is still an answer"),
            Decision::Deny,
            "an input that ended cannot approve anything"
        );
    }

    #[test]
    fn the_question_is_on_the_terminal_before_an_answer_is_read() {
        let pushed = Rc::new(Cell::new(0));
        let mut answers = Asked {
            sink: std::io::Cursor::new(b"1\n".to_vec()),
            pushed: &pushed,
            seen_at_read: Cell::new(0),
        };
        let offered = options();
        let chosen = ask(
            &mut answers,
            &mut Pushing {
                sink: Vec::new(),
                pushed: pushed.clone(),
            },
            &call(),
            &offered,
        )
        .expect("an answer was read");
        assert_eq!(
            chosen,
            Decision::Choose {
                option_id: offered[0].id.clone()
            },
            "the numbered answer picked a different button"
        );
        assert!(
            answers.seen_at_read.get() > 0,
            "the reader was reached before the question was pushed out",
        );
    }

    /// A writer that counts what it has actually pushed, so a reader can tell whether it was shown anything.
    struct Pushing<W: Write> {
        sink: W,
        pushed: Rc<Cell<usize>>,
    }

    impl<W: Write> Write for Pushing<W> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.sink.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.pushed.set(self.pushed.get() + 1);
            self.sink.flush()
        }
    }

    /// A reader that records how much had been pushed at the moment it was first asked for an answer.
    struct Asked<'a, R: io::BufRead> {
        sink: R,
        pushed: &'a Cell<usize>,
        seen_at_read: Cell<usize>,
    }

    impl<R: io::BufRead> io::Read for Asked<'_, R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.seen_at_read.set(self.pushed.get());
            self.sink.read(buf)
        }
    }

    impl<R: io::BufRead> io::BufRead for Asked<'_, R> {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            self.seen_at_read.set(self.pushed.get());
            self.sink.fill_buf()
        }

        fn consume(&mut self, amt: usize) {
            self.sink.consume(amt);
        }
    }

    #[test]
    fn an_arriving_chunk_shows_on_the_terminal_before_the_turn_ends() {
        let mut screen = Screen::default();
        let mut printer = Printer::new(&mut screen);
        printer
            .event(&Event::TextDelta {
                turn_id: "t-1".to_string(),
                text: "xin ".to_string(),
            })
            .expect("the terminal takes the chunk");
        assert_eq!(
            String::from_utf8(screen.shown.clone()).expect("the answer is text"),
            "xin ",
            "a chunk was held back to be shown with a later line",
        );
    }

    /// A terminal that shows only what has been pushed out, which is what a line-buffered writer does.
    #[derive(Default)]
    struct Screen {
        buffered: Vec<u8>,
        shown: Vec<u8>,
    }

    impl Write for Screen {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.buffered.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.shown.append(&mut self.buffered);
            Ok(())
        }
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
}
