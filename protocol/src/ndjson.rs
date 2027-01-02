//! NDJSON framing: one JSON object per `\n`-terminated line, UTF-8, no other whitespace protocol.
//!
//! A returned error ends the stream: the offending line is already consumed, so the caller closes
//! the transport instead of pushing more bytes through a decoder that has lost sync with the writer.

use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::event::{Event, Frame, SCHEMA_VERSION};

/// Why a whole event could not be written.
#[derive(Debug)]
pub struct EncodeError(serde_json::Error);

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "frame did not serialize: {}", self.0)
    }
}

impl std::error::Error for EncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// Why a frame could not be read. Line numbers are 1-based over the frames the decoder has seen.
#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    NotUtf8 { line: usize },
    Malformed { line: usize, message: String },
    UnsupportedSchema { line: usize, found: u32 },
    UnterminatedLine { bytes: usize },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8 { line } => write!(f, "line {line} is not valid utf-8"),
            Self::Malformed { line, message } => {
                write!(f, "line {line} is not one json object: {message}")
            }
            Self::UnsupportedSchema { line, found } => write!(
                f,
                "line {line} declares schema {found}, this build speaks {SCHEMA_VERSION}"
            ),
            Self::UnterminatedLine { bytes } => write!(
                f,
                "stream ended with {bytes} byte(s) after the last newline: a frame was cut in half"
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Write one object as a single frame, newline included. Anything that travels as a `Frame` goes
/// through here, so a card and an event cannot end up with different framing rules.
pub fn encode_frame<T: Serialize>(payload: &T) -> Result<Vec<u8>, EncodeError> {
    let mut bytes = serde_json::to_vec(&Frame {
        v: SCHEMA_VERSION,
        event: payload,
    })
    .map_err(EncodeError)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Write one event as a single frame, newline included.
pub fn encode_line(event: &Event) -> Result<Vec<u8>, EncodeError> {
    encode_frame(event)
}

/// Read one standalone frame. A stream reader keeps its own line counter; a caller holding a single
/// line is on line 1 by definition.
pub fn decode_frame<T: DeserializeOwned>(text: &str) -> Result<T, DecodeError> {
    frame_at(text, 1)
}

/// Turns a byte stream into events, holding whatever sits after the last newline.
#[derive(Debug)]
pub struct Decoder {
    buffer: Vec<u8>,
    next_line: usize,
}

impl Default for Decoder {
    fn default() -> Self {
        Self {
            buffer: Vec::new(),
            next_line: 1,
        }
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes as they arrive. Bytes without a newline stay buffered for the next call.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Event>, DecodeError> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(index) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line = self.buffer.drain(..=index).collect::<Vec<u8>>();
            let number = self.next_line;
            self.next_line += 1;
            let text = std::str::from_utf8(&line[..line.len() - 1])
                .map_err(|_| DecodeError::NotUtf8 { line: number })?;
            if text.trim().is_empty() {
                continue;
            }
            events.push(frame_at(text, number)?);
        }
        Ok(events)
    }

    /// Bytes buffered so far that no newline has completed. Exposed so a consumer can notice a writer
    /// that stopped mid-frame instead of waiting forever on a cap this repo has not measured.
    pub fn pending_bytes(&self) -> usize {
        self.buffer.len()
    }

    /// Close the framing. Leftover bytes are a truncated frame, never a best-effort event.
    pub fn finish(&mut self) -> Result<Vec<Event>, DecodeError> {
        if self.buffer.is_empty() {
            return Ok(Vec::new());
        }
        Err(DecodeError::UnterminatedLine {
            bytes: self.buffer.len(),
        })
    }
}

/// Decode a buffer that is already complete.
pub fn decode_all(bytes: &[u8]) -> Result<Vec<Event>, DecodeError> {
    let mut decoder = Decoder::new();
    let mut events = decoder.push(bytes)?;
    events.extend(decoder.finish()?);
    Ok(events)
}

fn frame_at<T: DeserializeOwned>(text: &str, number: usize) -> Result<T, DecodeError> {
    let frame: Frame<T> = serde_json::from_str(text).map_err(|why| DecodeError::Malformed {
        line: number,
        message: why.to_string(),
    })?;
    if frame.v != SCHEMA_VERSION {
        return Err(DecodeError::UnsupportedSchema {
            line: number,
            found: frame.v,
        });
    }
    Ok(frame.event)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{LogLevel, Outcome, ToolStatus};
    use crate::record::Timing;

    fn sample() -> Vec<Event> {
        vec![
            Event::StreamOpen {
                schema_version: SCHEMA_VERSION,
                workspace: "felinum".to_string(),
                backend: "acp:opencode".to_string(),
            },
            Event::TurnStarted {
                turn_id: "t-1".to_string(),
            },
            Event::ToolCall {
                turn_id: "t-1".to_string(),
                call_id: "c-1".to_string(),
                tool: "list_dir".to_string(),
                args: serde_json::json!({"path": "protocol/src"}),
            },
            Event::ToolResult {
                turn_id: "t-1".to_string(),
                call_id: "c-1".to_string(),
                tool: "list_dir".to_string(),
                status: ToolStatus::Completed,
                summary: "3 files".to_string(),
            },
            Event::Log {
                turn_id: None,
                level: LogLevel::Warn,
                message: "rate limit close".to_string(),
            },
            Event::TurnFinished {
                turn_id: "t-1".to_string(),
                outcome: Outcome::Completed,
                timing: Timing {
                    seconds: Some(3),
                    tokens: Some(120),
                    credits: None,
                },
            },
            Event::StreamClosed {
                outcome: Outcome::Completed,
            },
        ]
    }

    fn stream(events: &[Event]) -> Vec<u8> {
        events
            .iter()
            .flat_map(|event| encode_line(event).expect("event encodes"))
            .collect()
    }

    #[test]
    fn a_frame_ends_with_exactly_one_newline() {
        let bytes = encode_line(&Event::TurnStarted {
            turn_id: "t-1".to_string(),
        })
        .expect("event encodes");
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 1);
    }

    #[test]
    fn a_whole_stream_decodes_back_to_the_same_events() {
        let events = sample();
        let decoded = decode_all(&stream(&events)).expect("stream decodes");
        assert_eq!(decoded, events);
    }

    #[test]
    fn bytes_may_arrive_in_any_chunking() {
        let events = sample();
        let bytes = stream(&events);
        for size in 1..=bytes.len() {
            let mut decoder = Decoder::new();
            let mut decoded = Vec::new();
            for chunk in bytes.chunks(size) {
                decoded.extend(decoder.push(chunk).expect("chunk decodes"));
            }
            decoded.extend(decoder.finish().expect("stream ends clean"));
            assert_eq!(decoded, events, "chunk size {size} changed the events");
        }
    }

    #[test]
    fn a_partial_frame_stays_buffered_and_is_visible() {
        let bytes = encode_line(&Event::TurnStarted {
            turn_id: "t-1".to_string(),
        })
        .expect("event encodes");
        let mut decoder = Decoder::new();
        let (head, tail) = bytes.split_at(bytes.len() - 3);
        assert!(decoder.push(head).expect("head decodes").is_empty());
        assert_eq!(decoder.pending_bytes(), head.len());
        let events = decoder.push(tail).expect("tail completes the frame");
        assert_eq!(events.len(), 1);
        assert_eq!(decoder.pending_bytes(), 0);
    }

    #[test]
    fn a_truncated_tail_is_an_error_not_a_short_event() {
        const CUT: &[u8] = br#"{"v":1,"type":"turn_started","turn_""#;
        let mut decoder = Decoder::new();
        decoder.push(CUT).expect("nothing complete yet");
        let error = decoder.finish().expect_err("tail is cut");
        assert_eq!(
            error,
            DecodeError::UnterminatedLine { bytes: CUT.len() },
            "the leftover count is what a caller compares against a cap"
        );
        assert!(
            error.to_string().contains("cut in half"),
            "message unreadable: {error}"
        );
    }

    #[test]
    fn blank_lines_are_skipped_and_line_numbers_still_count_them() {
        let mut decoder = Decoder::new();
        let events = decoder
            .push(b"\n\n{\"v\":1,\"type\":\"turn_started\",\"turn_id\":\"t-1\"}\n")
            .expect("blank lines are tolerated");
        assert_eq!(events.len(), 1);
        let error = decoder.push(b"{oops}\n").expect_err("garbage is reported");
        assert!(
            matches!(error, DecodeError::Malformed { line: 4, .. }),
            "line numbering counted wrong: {error:?}"
        );
    }

    #[test]
    fn an_unknown_schema_version_is_refused_rather_than_guessed() {
        let error = decode_all(b"{\"v\":2,\"type\":\"turn_started\",\"turn_id\":\"t-1\"}\n")
            .expect_err("future schema must not decode");
        assert_eq!(error, DecodeError::UnsupportedSchema { line: 1, found: 2 });
        assert!(
            error.to_string().contains("speaks 1"),
            "message unreadable: {error}"
        );
    }

    #[test]
    fn an_unknown_event_type_names_itself() {
        let error = decode_all(b"{\"v\":1,\"type\":\"quantum_update\"}\n")
            .expect_err("unknown type must not decode");
        match error {
            DecodeError::Malformed { message, .. } => {
                assert!(
                    message.contains("quantum_update"),
                    "the offending type is not named: {message}"
                );
            }
            other => panic!("expected a malformed line, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_without_the_version_field_is_rejected() {
        let error = decode_all(b"{\"type\":\"turn_started\",\"turn_id\":\"t-1\"}\n")
            .expect_err("version is mandatory");
        assert!(matches!(error, DecodeError::Malformed { .. }));
    }

    #[test]
    fn invalid_utf8_is_reported_as_such() {
        let error = decode_all(b"{\"v\":1,\"text\":\"\xff\xfe\"}\n").expect_err("bad bytes");
        assert_eq!(error, DecodeError::NotUtf8 { line: 1 });
    }

    #[test]
    fn embedded_newlines_cannot_forge_a_second_frame() {
        let bytes = encode_line(&Event::TextDelta {
            turn_id: "t-1".to_string(),
            text: "two\nlines".to_string(),
        })
        .expect("event encodes");
        assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 1);
        let events = decode_all(&bytes).expect("stream decodes");
        assert_eq!(events.len(), 1);
    }
}
