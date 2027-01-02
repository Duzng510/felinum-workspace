//! One ACP turn, told as the frames the wire carries.
//!
//! The mapper is where two vocabularies meet: an agent reports chunks, tool states and a stop reason in the
//! shape its protocol uses, and the consumer reads `Event`. Nothing is invented to make a line fit. A field
//! the agent did not report stays absent, a kind this build has no event for is reported by the name the
//! agent gave it, and a turn that cannot be closed is said to have been broken off rather than ended.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use protocol::{Event, LogLevel, Outcome, Timing, ToolStatus};

use crate::acp::{TurnOutcome, Update};

/// The stop reasons this build knows the meaning of. Anything else fails the turn and says what it was,
/// because a reason nobody recognised must not quietly read as a clean end.
const KNOWN_STOP_REASONS: &[&str] = &[
    "end_turn",
    "cancelled",
    "max_tokens",
    "max_turn_requests",
    "refusal",
];

/// What the agent's own word for the end of a turn means on the wire.
pub fn map_outcome(stop_reason: &str) -> Outcome {
    match stop_reason {
        "end_turn" => Outcome::Completed,
        "cancelled" => Outcome::Cancelled,
        _ => Outcome::Failed,
    }
}

/// The turn being narrated: its id, the calls it has announced, and what it said.
#[derive(Debug)]
pub struct Turn {
    turn_id: String,
    started: Instant,
    names: HashMap<String, String>,
    text: String,
}

impl Turn {
    /// Start narrating a turn. The clock starts here, so the cost a turn reports is the time the sidecar
    /// spent waiting for that turn and nothing else.
    pub fn new(turn_id: &str) -> Self {
        Self {
            turn_id: turn_id.to_string(),
            started: Instant::now(),
            names: HashMap::new(),
            text: String::new(),
        }
    }

    pub fn id(&self) -> &str {
        &self.turn_id
    }

    /// The frame that opens a turn.
    pub fn opened(&self) -> Event {
        Event::TurnStarted {
            turn_id: self.turn_id.clone(),
        }
    }

    /// The answer the turn produced, which is what a later record searches on. Reasoning is not an answer
    /// and never joins it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How long the turn has run so far. Whole seconds, because that is the unit the wire counts in and a
    /// finer number would be a precision nothing downstream is allowed to depend on.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// The frames one reported line of progress produces. A line this build cannot place still produces a
    /// frame, so a stream says what the agent sent rather than going quiet on it.
    pub fn push(&mut self, update: Update) -> Vec<Event> {
        match update {
            Update::Message { text } => {
                if text.is_empty() {
                    return Vec::new();
                }
                self.text.push_str(&text);
                vec![Event::TextDelta {
                    turn_id: self.turn_id.clone(),
                    text,
                }]
            }
            Update::Thought { text } => {
                vec![self.log(LogLevel::Info, format!("reasoning: {text}"))]
            }
            Update::ToolCall { id, name, input } => match name {
                Some(name) => {
                    self.names.insert(id.clone(), name.clone());
                    vec![Event::ToolCall {
                        turn_id: self.turn_id.clone(),
                        call_id: id,
                        tool: name,
                        args: input,
                    }]
                }
                None => vec![self.log(
                    LogLevel::Warn,
                    format!("a tool call came with no name to report (call {id})"),
                )],
            },
            Update::ToolUpdate {
                id,
                name,
                status,
                output,
            } => {
                let tool = match self.names.get(&id).cloned().or(name) {
                    Some(tool) => tool,
                    None => {
                        return vec![self.log(
                            LogLevel::Warn,
                            format!("a tool result came for a call nobody announced (call {id})"),
                        )];
                    }
                };
                match report(&status) {
                    Report::Running => Vec::new(),
                    Report::Unrecognised => vec![self.log(
                        LogLevel::Warn,
                        format!(
                            "a tool result came with a status this build has no arm for: {status}"
                        ),
                    )],
                    Report::Done(status) => vec![Event::ToolResult {
                        turn_id: self.turn_id.clone(),
                        call_id: id,
                        tool,
                        status,
                        summary: output.unwrap_or_default(),
                    }],
                }
            }
            Update::Info { title } => vec![self.log(LogLevel::Info, format!("title: {title}"))],
            Update::Usage { used, size } => {
                vec![self.log(LogLevel::Info, format!("context {used} of {size}"))]
            }
            Update::Other { kind } => vec![self.log(
                LogLevel::Info,
                format!("an update this build does not carry: {kind}"),
            )],
        }
    }

    /// Close the turn with what the agent answered. A turn that did not end cleanly says so in its own
    /// frame, because `Outcome` carries no reason and the reason is the part a reader acts on.
    pub fn finish(&self, answered: &TurnOutcome) -> Vec<Event> {
        let mapped = map_outcome(&answered.stop_reason);
        let mut events = Vec::new();
        if mapped != Outcome::Completed {
            let named = if answered.stop_reason.is_empty() {
                "no reason at all".to_string()
            } else if KNOWN_STOP_REASONS.contains(&answered.stop_reason.as_str()) {
                answered.stop_reason.clone()
            } else {
                format!(
                    "{} (a reason this build has not seen)",
                    answered.stop_reason
                )
            };
            events.push(self.log(
                LogLevel::Warn,
                format!("the turn stopped because the agent reported {named}"),
            ));
        }
        events.push(self.finished(mapped, answered.tokens));
        events
    }

    /// Break a turn off. The cost it already ran into is still reported: a turn that died mid-answer spent
    /// real time, and a record that says nothing was spent is wrong in the useful direction.
    pub fn abort(&self, message: &str) -> Vec<Event> {
        vec![
            self.log(
                LogLevel::Error,
                format!("the turn ended before an answer: {message}"),
            ),
            self.finished(Outcome::Failed, None),
        ]
    }

    fn log(&self, level: LogLevel, message: String) -> Event {
        Event::Log {
            turn_id: Some(self.turn_id.clone()),
            level,
            message,
        }
    }

    fn finished(&self, outcome: Outcome, tokens: Option<u64>) -> Event {
        Event::TurnFinished {
            turn_id: self.turn_id.clone(),
            outcome,
            timing: Timing {
                seconds: Some(self.elapsed().as_secs()),
                tokens,
                // The sidecar has no meter for what a turn costs in credits, and an agent that reports a
                // price in another unit does not get to fill this arm with it.
                credits: None,
            },
        }
    }
}

/// What an agent's tool state is telling the consumer. A state still in progress is not a result, and a
/// state this build has never seen is not a result either — but the two differ, because one is normal and
/// the other is a protocol the wire has not been updated for.
enum Report {
    Done(ToolStatus),
    Running,
    Unrecognised,
}

fn report(status: &str) -> Report {
    match status {
        "completed" => Report::Done(ToolStatus::Completed),
        "failed" => Report::Done(ToolStatus::Failed),
        "cancelled" => Report::Done(ToolStatus::Interrupted),
        "pending" | "in_progress" => Report::Running,
        _ => Report::Unrecognised,
    }
}

#[cfg(test)]
mod tests {
    use protocol::{Event, LogLevel, Outcome, Timing, ToolStatus, decode_all, encode_line};
    use serde_json::json;

    use super::*;
    use crate::acp::TurnOutcome;

    fn turn() -> Turn {
        Turn::new("t-1")
    }

    fn announced() -> Update {
        Update::ToolCall {
            id: "call_1".to_string(),
            name: Some("bash".to_string()),
            input: json!({"command": "ls -1"}),
        }
    }

    fn result(status: &str, output: Option<&str>) -> Update {
        Update::ToolUpdate {
            id: "call_1".to_string(),
            name: None,
            status: status.to_string(),
            output: output.map(str::to_string),
        }
    }

    fn message(events: &[Event]) -> Vec<String> {
        events
            .iter()
            .map(|event| match event {
                Event::Log { message, .. } => message.clone(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn an_answer_grows_from_the_chunks_the_agent_sent() {
        let mut turn = turn();
        assert_eq!(
            turn.push(Update::Message {
                text: "xin ".to_string(),
            }),
            vec![Event::TextDelta {
                turn_id: "t-1".to_string(),
                text: "xin ".to_string(),
            }],
        );
        turn.push(Update::Message {
            text: "chào".to_string(),
        });
        assert_eq!(
            turn.push(Update::Message {
                text: String::new(),
            }),
            Vec::new(),
            "an empty chunk says nothing, so it must not arrive as an empty delta",
        );
        assert_eq!(turn.text(), "xin chào");
    }

    #[test]
    fn reasoning_is_a_log_line_and_never_part_of_the_answer() {
        let mut turn = turn();
        assert_eq!(
            turn.push(Update::Thought {
                text: "đọc tệp trước đã".to_string(),
            }),
            vec![Event::Log {
                turn_id: Some("t-1".to_string()),
                level: LogLevel::Info,
                message: "reasoning: đọc tệp trước đã".to_string(),
            }],
        );
        assert_eq!(turn.text(), "");
    }

    #[test]
    fn a_call_keeps_its_name_so_a_later_result_can_be_read_without_one() {
        let mut turn = turn();
        assert_eq!(
            turn.push(announced()),
            vec![Event::ToolCall {
                turn_id: "t-1".to_string(),
                call_id: "call_1".to_string(),
                tool: "bash".to_string(),
                args: json!({"command": "ls -1"}),
            }],
        );
        assert_eq!(
            turn.push(result("in_progress", None)),
            Vec::new(),
            "a tool that is still running has no result to report",
        );
        assert_eq!(
            turn.push(result("completed", Some("docs\n"))),
            vec![Event::ToolResult {
                turn_id: "t-1".to_string(),
                call_id: "call_1".to_string(),
                tool: "bash".to_string(),
                status: ToolStatus::Completed,
                summary: "docs\n".to_string(),
            }],
        );
    }

    #[test]
    fn a_result_without_an_output_says_so_by_being_empty_not_by_being_invented() {
        let mut turn = turn();
        turn.push(announced());
        let events = turn.push(result("failed", None));
        assert_eq!(
            events,
            vec![Event::ToolResult {
                turn_id: "t-1".to_string(),
                call_id: "call_1".to_string(),
                tool: "bash".to_string(),
                status: ToolStatus::Failed,
                summary: String::new(),
            }],
        );
        assert_eq!(
            turn.push(result("cancelled", None))[0],
            Event::ToolResult {
                turn_id: "t-1".to_string(),
                call_id: "call_1".to_string(),
                tool: "bash".to_string(),
                status: ToolStatus::Interrupted,
                summary: String::new(),
            },
        );
    }

    #[test]
    fn a_status_this_build_has_not_seen_is_a_warning_and_not_a_result() {
        let mut turn = turn();
        turn.push(announced());
        assert_eq!(
            message(&turn.push(result("aborted_by_watchdog", Some("dead")))),
            vec!["a tool result came with a status this build has no arm for: aborted_by_watchdog"],
        );
    }

    #[test]
    fn a_call_with_no_name_is_reported_and_stays_unannounced() {
        let mut turn = turn();
        assert_eq!(
            message(&turn.push(Update::ToolCall {
                id: "call_2".to_string(),
                name: None,
                input: json!({}),
            })),
            vec!["a tool call came with no name to report (call call_2)"],
        );
        assert_eq!(
            message(&turn.push(Update::ToolUpdate {
                id: "call_2".to_string(),
                name: None,
                status: "completed".to_string(),
                output: None,
            })),
            vec!["a tool result came for a call nobody announced (call call_2)"],
        );
    }

    #[test]
    fn a_result_for_a_call_nobody_announced_names_the_call_it_came_for() {
        let mut turn = turn();
        assert_eq!(
            message(&turn.push(result("completed", None))),
            vec!["a tool result came for a call nobody announced (call call_1)"],
        );
    }

    #[test]
    fn progress_this_build_has_no_event_for_arrives_named() {
        let mut turn = turn();
        assert_eq!(
            message(&turn.push(Update::Info {
                title: "danh sách tệp".to_string(),
            })),
            vec!["title: danh sách tệp"],
        );
        assert_eq!(
            message(&turn.push(Update::Usage {
                used: 5197,
                size: 200_000,
            })),
            vec!["context 5197 of 200000"],
        );
        assert_eq!(
            message(&turn.push(Update::Other {
                kind: "plan".to_string(),
            })),
            vec!["an update this build does not carry: plan"],
        );
    }

    #[test]
    fn a_clean_end_closes_the_turn_with_the_cost_and_no_warning() {
        let turn = turn();
        assert_eq!(
            turn.finish(&TurnOutcome {
                stop_reason: "end_turn".to_string(),
                tokens: Some(10_309),
            }),
            vec![Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Completed,
                timing: Timing {
                    seconds: Some(0),
                    tokens: Some(10_309),
                    credits: None,
                },
            }],
        );
    }

    #[test]
    fn a_turn_that_did_not_finish_cleanly_says_why_in_a_frame() {
        let turn = turn();
        let events = turn.finish(&TurnOutcome {
            stop_reason: "refusal".to_string(),
            tokens: None,
        });
        assert_eq!(
            message(&events[..1]),
            vec!["the turn stopped because the agent reported refusal"],
        );
        assert_eq!(last_outcome(&events), Outcome::Failed);
        assert_eq!(
            last_outcome(&turn.finish(&TurnOutcome {
                stop_reason: "cancelled".to_string(),
                tokens: None,
            })),
            Outcome::Cancelled,
        );
    }

    #[test]
    fn a_stop_reason_nobody_has_seen_fails_the_turn_and_says_it_is_unrecognised() {
        let turn = turn();
        let events = turn.finish(&TurnOutcome {
            stop_reason: "went_home".to_string(),
            tokens: None,
        });
        assert_eq!(
            message(&events[..1]),
            vec![
                "the turn stopped because the agent reported went_home (a reason this build has not seen)"
            ],
        );
        assert_eq!(last_outcome(&events), Outcome::Failed);

        let silent = turn.finish(&TurnOutcome {
            stop_reason: String::new(),
            tokens: None,
        });
        assert_eq!(
            message(&silent[..1]),
            vec!["the turn stopped because the agent reported no reason at all"],
        );
    }

    #[test]
    fn a_turn_broken_off_still_reports_the_time_it_spent() {
        let turn = turn();
        let events = turn.abort("the agent closed its output mid-answer");
        assert_eq!(
            message(&events[..1]),
            vec!["the turn ended before an answer: the agent closed its output mid-answer"],
        );
        assert_eq!(
            events[1],
            Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Failed,
                timing: Timing {
                    seconds: Some(0),
                    tokens: None,
                    credits: None,
                },
            },
        );
    }

    #[test]
    fn every_frame_a_turn_emits_reads_back_through_the_wire() {
        let mut turn = turn();
        let mut events = vec![turn.opened()];
        for update in [
            Update::Thought {
                text: "nghĩ".to_string(),
            },
            announced(),
            result("completed", Some("ok")),
            Update::Message {
                text: "xong".to_string(),
            },
            Update::Other {
                kind: "plan".to_string(),
            },
        ] {
            events.extend(turn.push(update));
        }
        events.extend(turn.finish(&TurnOutcome {
            stop_reason: "end_turn".to_string(),
            tokens: Some(7),
        }));

        let bytes = events
            .iter()
            .map(|event| encode_line(event).expect("an event frames"))
            .collect::<Vec<Vec<u8>>>()
            .concat();
        assert_eq!(decode_all(&bytes).expect("the stream reads back"), events);
    }

    fn last_outcome(events: &[Event]) -> Outcome {
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::TurnFinished { outcome, .. } => Some(*outcome),
                _ => None,
            })
            .expect("a close always ends the turn")
    }
}
