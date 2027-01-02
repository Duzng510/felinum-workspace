//! Event types on the sidecar stream. Wire names are part of the contract and stay in English.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::handoff::Verdict;
use crate::record::Timing;

/// The schema this build emits and accepts. A frame carrying any other value is refused, not guessed
/// at: `Frame` reads it before the event itself is decoded.
pub const SCHEMA_VERSION: u32 = 1;

/// One NDJSON frame: the schema version plus the payload, flattened into the same JSON object.
/// `Frame<&T>` is what gets written; `Frame<T>` is what comes back from a reader. `v` is read before
/// the payload, so a stream of events and a lone handoff object refuse the same way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame<T> {
    pub v: u32,
    #[serde(flatten)]
    pub event: T,
}

/// What the sidecar reports while a turn runs. Every variant carries its `turn_id` except the two
/// stream-level ones, which bound the whole stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// First frame of a stream. `workspace` is a display label, never an absolute path — the root
    /// stays in the sidecar so nothing leaks a machine path onto the wire.
    StreamOpen {
        schema_version: u32,
        workspace: String,
        backend: String,
    },
    TurnStarted {
        turn_id: String,
    },
    /// Model output appended verbatim. The text is untrusted content and is never executed here.
    TextDelta {
        turn_id: String,
        text: String,
    },
    /// A tool the backend asked to run. `args` keeps the model's own shape: the catalog that gives
    /// those arguments meaning arrives with the tool plane.
    ToolCall {
        turn_id: String,
        call_id: String,
        tool: String,
        args: Value,
    },
    ToolResult {
        turn_id: String,
        call_id: String,
        tool: String,
        status: ToolStatus,
        summary: String,
    },
    /// A handoff card that got an answer. `turn_id` is null while the decision is what gates the turn
    /// it will start. The verdict carries the whole reason: a decision is a wire fact, not a paragraph
    /// (law #13).
    HandoffDecision {
        turn_id: Option<String>,
        card_id: String,
        unit_id: String,
        plan_revision: String,
        verdict: Verdict,
    },
    /// Diagnostics for the human. `turn_id` is null for anything not tied to a turn.
    Log {
        turn_id: Option<String>,
        level: LogLevel,
        message: String,
    },
    TurnFinished {
        turn_id: String,
        outcome: Outcome,
        /// What the turn cost. The head row of a run block, so a stream that ends says what it took to
        /// get there: an arm the backend never reported stays null rather than becoming a zero.
        timing: Timing,
    },
    StreamClosed {
        outcome: Outcome,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Completed,
    Failed,
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Failed,
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Timing;

    fn encode(event: &Event) -> String {
        let bytes = serde_json::to_vec(&Frame {
            v: SCHEMA_VERSION,
            event,
        })
        .expect("event serializes");
        String::from_utf8(bytes).expect("serialization is utf-8")
    }

    #[test]
    fn the_type_discriminator_sits_beside_the_payload() {
        let json = encode(&Event::TurnStarted {
            turn_id: "t-1".to_string(),
        });
        assert_eq!(json, r#"{"v":1,"type":"turn_started","turn_id":"t-1"}"#);
    }

    #[test]
    fn field_order_follows_the_declaration_not_the_alphabet() {
        let json = encode(&Event::StreamOpen {
            schema_version: SCHEMA_VERSION,
            workspace: "felinum".to_string(),
            backend: "acp:qoder".to_string(),
        });
        assert_eq!(
            json,
            r#"{"v":1,"type":"stream_open","schema_version":1,"workspace":"felinum","backend":"acp:qoder"}"#
        );
    }

    #[test]
    fn an_absent_turn_id_writes_null_rather_than_vanishing() {
        let json = encode(&Event::Log {
            turn_id: None,
            level: LogLevel::Warn,
            message: "backend is slow".to_string(),
        });
        assert_eq!(
            json,
            r#"{"v":1,"type":"log","turn_id":null,"level":"warn","message":"backend is slow"}"#
        );
    }

    #[test]
    fn object_arguments_keep_the_order_the_model_sent() {
        let json = encode(&Event::ToolCall {
            turn_id: "t-1".to_string(),
            call_id: "c-9".to_string(),
            tool: "read_file".to_string(),
            args: serde_json::from_str(r#"{"path":"b.txt","offset":10,"first":"a"}"#)
                .expect("object parses"),
        });
        assert!(
            json.contains(r#""args":{"path":"b.txt","offset":10,"first":"a"}"#),
            "key order changed under feature unification: {json}"
        );
    }

    #[test]
    fn enums_travel_as_snake_case_names() {
        assert_eq!(
            encode(&Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Cancelled,
                timing: Timing::default(),
            }),
            r#"{"v":1,"type":"turn_finished","turn_id":"t-1","outcome":"cancelled","timing":{"seconds":null,"tokens":null,"credits":null}}"#
        );
        assert_eq!(
            encode(&Event::StreamClosed {
                outcome: Outcome::Failed,
            }),
            r#"{"v":1,"type":"stream_closed","outcome":"failed"}"#
        );
    }

    #[test]
    fn the_close_of_a_turn_says_what_the_turn_cost() {
        let json = encode(&Event::TurnFinished {
            turn_id: "t-1".to_string(),
            outcome: Outcome::Completed,
            timing: Timing {
                seconds: Some(12),
                tokens: Some(3_400),
                credits: None,
            },
        });
        assert_eq!(
            json,
            r#"{"v":1,"type":"turn_finished","turn_id":"t-1","outcome":"completed","timing":{"seconds":12,"tokens":3400,"credits":null}}"#
        );
    }

    #[test]
    fn a_turn_that_reported_nothing_is_recorded_as_nothing_not_as_zero() {
        let json = encode(&Event::TurnFinished {
            turn_id: "t-1".to_string(),
            outcome: Outcome::Cancelled,
            timing: Timing::default(),
        });
        assert_eq!(
            json,
            r#"{"v":1,"type":"turn_finished","turn_id":"t-1","outcome":"cancelled","timing":{"seconds":null,"tokens":null,"credits":null}}"#
        );
    }

    #[test]
    fn the_decision_frame_names_the_card_it_gates() {
        let json = encode(&Event::HandoffDecision {
            turn_id: None,
            card_id: "card-u4".to_string(),
            unit_id: "u4".to_string(),
            plan_revision: "sha256:51195bab".to_string(),
            verdict: Verdict::Undecided,
        });
        assert_eq!(
            json,
            r#"{"v":1,"type":"handoff_decision","turn_id":null,"card_id":"card-u4","unit_id":"u4","plan_revision":"sha256:51195bab","verdict":"undecided"}"#
        );
    }

    #[test]
    fn a_decision_travels_as_the_verdict_alone() {
        let json = encode(&Event::HandoffDecision {
            turn_id: Some("t-1".to_string()),
            card_id: "card-u2".to_string(),
            unit_id: "u2".to_string(),
            plan_revision: "sha256:51195bab".to_string(),
            verdict: Verdict::ApprovedRevision,
        });
        assert!(
            !json.contains("reason") && !json.contains("objective"),
            "a verdict must not smuggle prose onto the wire: {json}"
        );
        let frame: Frame<Event> = serde_json::from_str(&json).expect("frame parses back");
        assert_eq!(frame.event, {
            Event::HandoffDecision {
                turn_id: Some("t-1".to_string()),
                card_id: "card-u2".to_string(),
                unit_id: "u2".to_string(),
                plan_revision: "sha256:51195bab".to_string(),
                verdict: Verdict::ApprovedRevision,
            }
        });
    }

    #[test]
    fn a_text_delta_survives_a_round_trip_byte_for_byte() {
        let event = Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: "đọc tệp xong, đang vá — 100%\nnext".to_string(),
        };
        let json = encode(&event);
        let frame: Frame<Event> = serde_json::from_str(&json).expect("frame parses back");
        assert_eq!(frame.event, event);
    }
}
