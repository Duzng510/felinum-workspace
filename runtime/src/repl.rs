//! The REPL: the same session a parent process drives, read by a person.
//!
//! Two lines carry the contract this row is about. `ready · …` says which driver answered, on which protocol
//! revision, under which session — and a driver that answered with a different revision gets a `refused · …`
//! line instead, before a prompt is ever sent. Both strings are pinned in the contract file, because an
//! operator reading them is the only way a version drift is noticed at all.
//!
//! A `--plan` session adds the approval surface: [`approval_question`] shows every card once, [`run_plan`]
//! records each answer on the stream and then runs one turn per card the answer cleared. An input that ends
//! is a refusal, never a default yes.

use std::io::{self, BufRead, Write};

use protocol::{
    CostCap, Event, HandoffCard, LeaseMode, LogLevel, Outcome, Scope, TeamPlanDag, ToolStatus,
    Verdict,
};
use serde_json::Value;

use crate::acp::{Decision, InitReport, PROTOCOL_VERSION, PermissionOption, Session};
use crate::serve::OpenError;
use crate::team::{Ledger, in_plan_order};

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

/// What the operator's one answer to a plan means for the batch it was asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Batch {
    /// One nod for the whole revision.
    Approve,
    /// Ask about each card, in the order the plan runs them.
    Each,
    /// Nothing runs.
    Refuse,
}

/// Read the batch answer. Anything this build cannot place on a button refuses: the default is the answer
/// that sends no work to a driver.
pub fn batch_choice(answer: &str) -> Batch {
    match answer.trim() {
        "1" => Batch::Approve,
        "2" => Batch::Each,
        _ => Batch::Refuse,
    }
}

/// A yes that has to be typed. An empty line, an `n`, and an answer that is neither are refusals.
fn answered_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "1")
}

/// The revision as a person reads it: long enough to compare against the file they approved, short enough to
/// read. The full stamp stays on the wire frame.
fn short_revision(revision: &str) -> String {
    let Some((algorithm, hex)) = revision.split_once(':') else {
        return revision.to_string();
    };
    let head: String = hex.chars().take(4).collect();
    if head.chars().count() == hex.chars().count() {
        format!("{algorithm}:{head}")
    } else {
        format!("{algorithm}:{head}…")
    }
}

/// The line that says what is being approved and what an edit costs: `revision` is the digest the plan's own
/// bytes prove, so re-wording a unit retires the answer given for it.
pub fn plan_header(plan: &TeamPlanDag) -> String {
    format!(
        "plan · {} · {} unit · {} — sửa plan là đổi hash, phê duyệt cũ mất hiệu lực",
        plan.plan_id,
        plan.units.len(),
        short_revision(&plan.revision)
    )
}

fn driver_word(backend: &str) -> &str {
    backend.strip_prefix("acp:").unwrap_or(backend)
}

fn scope_words(scope: &Scope) -> String {
    let mut parts = Vec::new();
    if !scope.write.is_empty() {
        parts.push(format!("write {}", scope.write.join(", ")));
    }
    if !scope.read.is_empty() {
        parts.push(format!("read {}", scope.read.join(", ")));
    }
    if parts.is_empty() {
        return "không phạm vi".to_string();
    }
    parts.join(" · ")
}

fn lease_word(mode: LeaseMode) -> &'static str {
    match mode {
        LeaseMode::SingleWriter => "single_writer",
        LeaseMode::ReadOnly => "read_only",
    }
}

fn cap_words(cap: CostCap) -> Option<String> {
    let mut arms = Vec::new();
    if let Some(seconds) = cap.seconds {
        arms.push(format!("{seconds}s"));
    }
    if let Some(tokens) = cap.tokens {
        arms.push(format!("{tokens}t"));
    }
    if let Some(credits) = cap.credits {
        arms.push(format!("{credits}c"));
    }
    if arms.is_empty() {
        return None;
    }
    Some(format!("cap {}", arms.join("/")))
}

/// One card, spelled out: what runs, what it may touch, under what claim, what ceiling, and what it asks the
/// child to carry. This is the object the answer attaches to.
pub fn card_line(card: &HandoffCard) -> String {
    let mut parts = vec![
        format!("  {} → {}", card.card_id, driver_word(&card.backend)),
        format!("[{}]", scope_words(&card.scope)),
        format!("lease {}", lease_word(card.lease.mode)),
        card.lane.to_string(),
        format!("jail {}", card.jail),
        format!("egress {}", card.egress),
    ];
    if let Some(cap) = cap_words(card.cap) {
        parts.push(cap);
    }
    if !card.env_allowlist.is_empty() {
        parts.push(format!("env {}", card.env_allowlist.join(",")));
    }
    parts.join(" · ")
}

/// The one question a batch is answered with. `1` is the row's point: forty cards, one nod, and the nod is
/// about the revision every one of them cites.
pub fn approval_question(plan: &TeamPlanDag, cards: &[HandoffCard]) -> String {
    let mut lines = vec![
        plan_header(plan),
        format!(
            "cần phê duyệt · {} bàn giao trên plan {}",
            cards.len(),
            plan.plan_id
        ),
    ];
    for card in cards {
        lines.push(card_line(card));
    }
    lines.push("  1. duyệt cả plan  2. từng bàn giao  3. từ chối  (Enter = từ chối)".to_string());
    lines.join("\n")
}

fn card_question(card: &HandoffCard) -> String {
    format!(
        "  duyệt {}? y = duyệt, n = từ chối (Enter = từ chối)",
        card.card_id
    )
}

/// The text a card's turn is run with: the unit the operator was shown — its objective and the paths the plan
/// declared — never the card's own payload. A card cannot widen a turn by what it says about itself.
pub fn turn_prompt(plan: &TeamPlanDag, card: &HandoffCard) -> Option<String> {
    let unit = plan.unit(&card.unit_id)?;
    let mut lines = vec![format!("{} (đơn vị {})", unit.objective, unit.unit_id)];
    if !unit.scope.write.is_empty() {
        lines.push(format!("write: {}", unit.scope.write.join(", ")));
    }
    if !unit.scope.read.is_empty() {
        lines.push(format!("read: {}", unit.scope.read.join(", ")));
    }
    Some(lines.join("\n"))
}

/// Run a plan instead of free chat: one question for the batch, every answer recorded on the stream, then one
/// turn per card the answer cleared.
///
/// The reader is the same one the prompts come off, and an input that ends refuses: nobody is assumed to have
/// said yes. A card that is refused is not re-asked, and a unit behind a refused one reports `Blocked` rather
/// than running anyway.
pub fn run_plan(
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    plan: &TeamPlanDag,
    cards: &[HandoffCard],
    ledger: &mut Ledger,
    turn: &mut dyn FnMut(&str, crate::Emit<'_>) -> Result<Outcome, String>,
) -> io::Result<()> {
    let mut printer = Printer::new(&mut *writer);
    let mut failed: Option<io::Error> = None;

    printer.break_line()?;
    writeln!(printer.out, "{}", approval_question(plan, cards))?;
    printer.out.flush()?;
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    match batch_choice(&answer) {
        Batch::Approve => ledger.approve_plan(cards),
        Batch::Refuse => ledger.deny_plan(cards),
        Batch::Each => {
            for card in in_plan_order(plan, cards) {
                printer.break_line()?;
                writeln!(printer.out, "{}", card_question(card))?;
                printer.out.flush()?;
                let mut answer = String::new();
                reader.read_line(&mut answer)?;
                ledger.answer(&card.card_id, answered_yes(&answer));
            }
        }
    }

    // Every card's answer goes on the stream, including the ones that never run: the record of the decision
    // is the point, not only the answers that went well.
    for card in in_plan_order(plan, cards) {
        let decided = Event::HandoffDecision {
            turn_id: None,
            card_id: card.card_id.clone(),
            unit_id: card.unit_id.clone(),
            plan_revision: ledger.revision().to_string(),
            verdict: ledger.verdict(plan, cards, card),
        };
        if let Err(error) = printer.event(&decided) {
            failed.get_or_insert(error);
        }
    }
    printer.break_line()?;
    if let Some(error) = failed.take() {
        return Err(error);
    }

    let mut ran = 0;
    for card in ledger.dispatchable(plan, cards) {
        let Some(prompt) = turn_prompt(plan, card) else {
            writeln!(
                printer.out,
                "!! bàn giao {} cites unit {} the plan does not carry",
                card.card_id, card.unit_id
            )?;
            continue;
        };
        ran += 1;
        let mut spoke = false;
        let mut emit = |event: &Event| {
            spoke = true;
            if let Err(error) = printer.event(event) {
                failed.get_or_insert(error);
            }
        };
        let result = turn(&prompt, &mut emit);
        printer.break_line()?;
        if let Some(error) = failed.take() {
            return Err(error);
        }
        if let Err(message) = result
            && !spoke
        {
            writeln!(printer.out, "!! {message}")?;
        }
    }
    if ran == 0 {
        writeln!(printer.out, "— không bàn giao nào chạy")?;
    }
    printer.out.flush()
}

#[cfg(test)]
mod tests {

    use std::cell::Cell;
    use std::rc::Rc;

    use protocol::{HandoffObject, Lease, SCHEMA_VERSION, Timing};

    use super::*;
    use crate::acp::ConfigOption;
    use crate::fixtures::{GRANTED, batch, card, plan, scope};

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

    #[test]
    fn the_plan_question_shows_every_card_once_and_says_what_the_numbers_mean() {
        let plan = plan(3);
        let cards = batch(&plan, 3);
        let read = approval_question(&plan, &cards);
        let lines: Vec<&str> = read.lines().collect();
        assert_eq!(
            lines.len(),
            cards.len() + 3,
            "the question grew a row: {read}"
        );
        assert!(
            lines[0].starts_with("plan · plan-t012 · 3 unit · sha256:"),
            "{read}"
        );
        assert!(
            lines[0].contains("sửa plan là đổi hash, phê duyệt cũ mất hiệu lực"),
            "the header let an edit keep an approval: {read}"
        );
        let shown = lines[0]
            .split("· sha256:")
            .last()
            .expect("the header states no revision")
            .split(' ')
            .next()
            .expect("the revision ran into the prose")
            .to_string();
        assert_eq!(
            shown.chars().count(),
            5,
            "the header printed something other than four digits and an ellipsis: {shown}"
        );
        assert!(shown.ends_with('…'), "the stamp was not shortened: {shown}");
        assert!(
            !read.contains(&plan.revision),
            "the whole digest went to the terminal: {read}"
        );
        assert_eq!(
            lines[1], "cần phê duyệt · 3 bàn giao trên plan plan-t012",
            "{read}"
        );
        assert!(lines[2].contains("card-00 → opencode"), "{read}");
        assert!(lines[2].contains("[write docs/u0.md]"), "{read}");
        assert!(lines[2].contains("cap 600s"), "{read}");
        assert!(lines[2].contains("env HOME,PATH"), "{read}");
        assert_eq!(
            lines.last(),
            Some(&"  1. duyệt cả plan  2. từng bàn giao  3. từ chối  (Enter = từ chối)"),
            "{read}"
        );

        assert_eq!(batch_choice("1"), Batch::Approve);
        assert_eq!(batch_choice("2"), Batch::Each);
        for answer in ["", "3", "x", "duyệt"] {
            assert_eq!(
                batch_choice(answer),
                Batch::Refuse,
                "an answer read as yes: {answer}"
            );
        }
    }

    #[test]
    fn a_card_line_names_the_claim_and_the_ceiling_the_way_the_wire_spells_them() {
        let plan = plan(1);
        let cards = batch(&plan, 1);
        let on_wire = String::from_utf8(
            HandoffObject::Card(cards[0].clone())
                .encode()
                .expect("encodes"),
        )
        .expect("frames are utf-8");
        assert!(on_wire.contains(r#""mode":"single_writer""#), "{on_wire}");
        let line = card_line(&cards[0]);
        assert!(line.contains("lease single_writer"), "{line}");
        assert!(line.contains("jail non-enforced"), "{line}");
        assert!(line.contains("egress provider-managed"), "{line}");

        let read_only = {
            let mut narrowed = card("card-ro", "u-00", &plan);
            narrowed.scope = scope(&[], &["docs/SPEC.md"]);
            narrowed.lease = Lease {
                mode: LeaseMode::ReadOnly,
                paths: vec![],
            };
            narrowed.cap = CostCap::default();
            card_line(&narrowed)
        };
        assert!(read_only.contains("lease read_only"), "{read_only}");
        assert!(read_only.contains("[read docs/SPEC.md]"), "{read_only}");
        assert!(
            !read_only.contains("cap "),
            "an unset ceiling was shown: {read_only}"
        );
    }

    #[test]
    fn a_batch_answer_is_asked_once_and_the_reader_that_ends_refuses() {
        let plan = plan(3);
        let cards = batch(&plan, 3);

        let pushed = Rc::new(Cell::new(0));
        let mut answers = Asked {
            sink: std::io::Cursor::new(b"1\n".to_vec()),
            pushed: &pushed,
            seen_at_read: Cell::new(0),
        };
        let mut turns: Vec<String> = Vec::new();
        let mut written = Vec::new();
        let mut ledger = Ledger::new(&plan, GRANTED);
        run_plan(
            &mut answers,
            &mut Pushing {
                sink: &mut written,
                pushed: pushed.clone(),
            },
            &plan,
            &cards,
            &mut ledger,
            &mut |text, emit| {
                turns.push(text.to_string());
                emit(&Event::TextDelta {
                    turn_id: "t".to_string(),
                    text: "làm xong".to_string(),
                });
                Ok(Outcome::Completed)
            },
        )
        .expect("the batch ran");
        assert!(
            answers.seen_at_read.get() > 0,
            "the batch question was read before it was pushed to the terminal"
        );
        assert_eq!(turns.len(), 3, "one nod did not clear the batch: {turns:?}");
        let read = String::from_utf8(written).expect("the transcript is utf-8");
        assert_eq!(
            read.matches("cần phê duyệt").count(),
            1,
            "forty cards were forty questions: {read}"
        );
        assert_eq!(
            read.matches("· bàn giao card-").count(),
            3,
            "a decision went unrecorded: {read}"
        );
        assert_eq!(read.matches("đã duyệt").count(), 3, "{read}");
        assert!(
            read.contains("làm xong"),
            "the turn's own answer was lost: {read}"
        );

        let mut nobody = std::io::Cursor::new(Vec::new());
        let mut silent = Ledger::new(&plan, GRANTED);
        let mut end_written = Vec::new();
        let mut asked = 0;
        run_plan(
            &mut nobody,
            &mut end_written,
            &plan,
            &cards,
            &mut silent,
            &mut |_text, _emit| {
                asked += 1;
                Ok(Outcome::Completed)
            },
        )
        .expect("a refusal is a finished run");
        assert_eq!(asked, 0, "an input that ended still dispatched a handoff");
        let read = String::from_utf8(end_written).expect("the transcript is utf-8");
        assert_eq!(read.matches(": từ chối").count(), 3, "{read}");
        assert!(
            !read.contains("đã duyệt"),
            "an ended input approved: {read}"
        );
        assert!(
            read.contains("— không bàn giao nào chạy"),
            "a run that sent nothing said nothing: {read}"
        );
    }

    #[test]
    fn a_per_card_answer_runs_only_the_cards_it_said_yes_to() {
        let plan = plan(3);
        let mut cards = batch(&plan, 3);
        // The file listed them newest-first: the operator is asked in the order the units run.
        cards.reverse();
        let mut answers = std::io::Cursor::new(b"2\ny\nn\ny\n".to_vec());
        let mut ledger = Ledger::new(&plan, GRANTED);
        let mut run_ids: Vec<String> = Vec::new();
        let mut written = Vec::new();
        run_plan(
            &mut answers,
            &mut written,
            &plan,
            &cards,
            &mut ledger,
            &mut |text, _emit| {
                run_ids.push(text.to_string());
                Ok(Outcome::Completed)
            },
        )
        .expect("the batch ran");
        assert_eq!(
            run_ids,
            ["unit 0 (đơn vị u-00)\nwrite: docs/u0.md".to_string()],
            "a card said no and still ran: {run_ids:?}"
        );
        let read = String::from_utf8(written).expect("the transcript is utf-8");
        let asked: Vec<String> = read
            .lines()
            .filter(|line| line.starts_with("  duyệt card-"))
            .map(|line| {
                line.trim_start_matches("  duyệt ")
                    .chars()
                    .take(7)
                    .collect()
            })
            .collect();
        assert_eq!(
            asked,
            ["card-00", "card-01", "card-02"],
            "the cards were asked in the order the file listed them: {asked:?}"
        );
        assert_eq!(
            read.matches("cần phê duyệt").count(),
            1,
            "the plan question was repeated for every card: {read}"
        );
        assert!(read.contains("· bàn giao card-01: từ chối"), "{read}");
        assert!(
            read.contains("· bàn giao card-02: bị chặn"),
            "the unit behind a refusal was not reported as stopped: {read}"
        );
        assert_eq!(read.matches("duyệt card-").count(), 3, "{read}");
    }

    #[test]
    fn a_turn_is_built_from_the_plan_and_never_from_the_card_that_asks_for_it() {
        let plan = plan(2);
        let mut asked = card("card-01", "u-01", &plan);
        asked.backend = "acp:codex".to_string();
        asked.scope = scope(&["elsewhere.md"], &["xtask/src/laws.rs"]);
        let prompt = turn_prompt(&plan, &asked).expect("the unit is in the plan");
        assert_eq!(
            prompt, "unit 1 (đơn vị u-01)\nwrite: docs/u1.md",
            "{prompt}"
        );
        assert!(
            !prompt.contains("codex"),
            "the card chose the driver: {prompt}"
        );
        assert!(
            !prompt.contains("elsewhere.md") && !prompt.contains("laws.rs"),
            "the card widened the turn: {prompt}"
        );
        let mut orphan = card("card-99", "u-01", &plan);
        orphan.unit_id = "u-07".to_string();
        assert!(
            turn_prompt(&plan, &orphan).is_none(),
            "a unit nobody approved was given a turn"
        );
    }

    #[test]
    fn a_card_that_reaches_past_its_unit_is_recorded_and_never_runs() {
        let plan = plan(2);
        let mut cards = batch(&plan, 2);
        cards[0].scope.read.push("docs/SPEC.md".to_string());
        let mut ledger = Ledger::new(&plan, GRANTED);
        let mut ran = 0;
        let mut written = Vec::new();
        run_plan(
            &mut "1\n".as_bytes(),
            &mut written,
            &plan,
            &cards,
            &mut ledger,
            &mut |_text, _emit| {
                ran += 1;
                Ok(Outcome::Completed)
            },
        )
        .expect("the batch ran");
        assert_eq!(ran, 1, "a card outside the plan was handed to a driver");
        let read = String::from_utf8(written).expect("the transcript is utf-8");
        assert!(
            read.contains("· bàn giao card-00: ngoài phạm vi"),
            "the wider card was not recorded as what it is: {read}"
        );
    }
}
