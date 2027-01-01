//! The wire between the sidecar and whoever reads it: event types, NDJSON framing, goldens.
//!
//! Leaf crate by contract (`docs/SPEC.md` §2): no async runtime, no TLS, no filesystem, no clock.
//! The sidecar owns the stream and the consumer only reads it; commands go the other way as Tauri
//! invokes, which is why they are not modelled here. `HandoffCard` and `TeamPlanDag` join this crate
//! with their own rows.

#![forbid(unsafe_code)]

pub mod event;
pub mod golden;
pub mod ndjson;

pub use event::{Event, Frame, LogLevel, Outcome, SCHEMA_VERSION, ToolStatus};
pub use golden::{EDGE_CASES, HAPPY_PATH};
pub use ndjson::{DecodeError, Decoder, EncodeError, decode_all, encode_line};
