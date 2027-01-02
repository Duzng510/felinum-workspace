//! The wire between the sidecar and whoever reads it: event types, NDJSON framing, handoff objects,
//! goldens.
//!
//! Leaf crate by contract (`docs/SPEC.md` §2): no async runtime, no TLS, no filesystem, no clock.
//! The sidecar owns the stream and the consumer only reads it; commands go the other way as Tauri
//! invokes, which is why they are not modelled here. A handoff is modelled, because it is not a
//! command: it is the object a decision leaves behind.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

pub mod event;
pub mod golden;
pub mod handoff;
pub mod ndjson;
pub mod record;
pub mod sha256;

pub use event::{Event, Frame, LogLevel, Outcome, SCHEMA_VERSION, ToolStatus};
pub use golden::{EDGE_CASES, HAPPY_PATH};
pub use handoff::{
    CostCap, Egress, HandoffCard, HandoffError, HandoffObject, Jail, Lane, Lease, LeaseMode,
    PlanUnit, Scope, TeamPlanDag, Verdict,
};
pub use ndjson::{
    DecodeError, Decoder, EncodeError, decode_all, decode_frame, encode_frame, encode_line,
};
pub use record::{RecordError, SessionRecord, Timing};

/// What the native lane may answer for itself. Handoff approval is a separate axis: this decides
/// whether a tool call inside a turn needs an answer, the approved plan revision decides whether a
/// work unit may run at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    /// Nothing is answered on the model's behalf.
    Ask,
    /// The read, write, run, patch and confirm families answer themselves. `always_write` widens the
    /// write family as one switch, never per tool.
    Auto,
    /// `Auto` plus memory. No level answers a card that reaches a person or a public host, and
    /// switching workspace clears whatever was remembered.
    Full,
}

impl ApprovalMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
            Self::Full => "full",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_levels_are_the_wire_spelling_and_nothing_else() {
        for mode in [ApprovalMode::Ask, ApprovalMode::Auto, ApprovalMode::Full] {
            let json = serde_json::to_string(&mode).expect("mode serializes");
            assert_eq!(json, format!("\"{}\"", mode.as_str()));
            let back: ApprovalMode = serde_json::from_str(&json).expect("mode parses back");
            assert_eq!(back, mode);
        }
    }

    #[test]
    fn an_unknown_approval_level_is_refused_not_defaulted() {
        assert!(serde_json::from_str::<ApprovalMode>("\"yolo\"").is_err());
    }
}
