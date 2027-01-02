//! Golden-byte parity: the bytes in `fixtures/protocol/*.ndjson` must equal what the encoder emits
//! for the same events, must match the copies in `crate::golden`, and must decode back to the same
//! events. The gate runs this file through its `rust-tests` check, so a flipped byte is a red gate
//! here, and accept mode is how a deliberate wire change rewrites both sides.
//!
//! Run `cargo test -p protocol --test golden_bytes -- --accept` to regenerate. Review the diff: every
//! changed byte is a wire-compatibility decision.

use std::fs;
use std::path::{Path, PathBuf};

use protocol::event::{Event, Frame, LogLevel, Outcome, SCHEMA_VERSION, ToolStatus};
use protocol::golden::{EDGE_CASES, HAPPY_PATH};
use protocol::handoff::Verdict;
use protocol::ndjson::{decode_all, encode_line};
use protocol::record::Timing;

/// A plan revision in the shape the wire carries it: the digest `TeamPlanDag::digest()` derives. The
/// goldens pin what a consumer has to read, so they pin a real one rather than a placeholder.
const PLAN_REVISION: &str =
    "sha256:51195bab4340fc13cfeb91cb818149df1016abcc7a2a6b770750b3d007b81e24";

fn decision(turn_id: Option<&str>, card_id: &str, unit_id: &str, verdict: Verdict) -> Event {
    Event::HandoffDecision {
        turn_id: turn_id.map(str::to_string),
        card_id: card_id.to_string(),
        unit_id: unit_id.to_string(),
        plan_revision: PLAN_REVISION.to_string(),
        verdict,
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/protocol")
}

fn read_fixture(name: &str) -> String {
    let path = fixture_dir().join(name);
    fs::read_to_string(&path).unwrap_or_else(|why| panic!("{} readable: {why}", path.display()))
}

/// The stream behind `HAPPY_PATH`: a whole session, every variant except the odd enum spellings.
fn happy_path() -> Vec<Event> {
    vec![
        Event::StreamOpen {
            schema_version: SCHEMA_VERSION,
            workspace: "felinum".to_string(),
            backend: "acp:opencode".to_string(),
        },
        Event::TurnStarted {
            turn_id: "t-1".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-1".to_string(),
            text: "Reading the ".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-1".to_string(),
            text: "registry".to_string(),
        },
        Event::ToolCall {
            turn_id: "t-1".to_string(),
            call_id: "c-1".to_string(),
            tool: "list_dir".to_string(),
            args: serde_json::from_str(r#"{"path":"protocol/src"}"#).expect("args parse"),
        },
        Event::ToolResult {
            turn_id: "t-1".to_string(),
            call_id: "c-1".to_string(),
            tool: "list_dir".to_string(),
            status: ToolStatus::Completed,
            summary: "3 files".to_string(),
        },
        decision(Some("t-1"), "card-u2", "u2", Verdict::ApprovedRevision),
        Event::Log {
            turn_id: None,
            level: LogLevel::Info,
            message: "workspace opened".to_string(),
        },
        Event::TurnFinished {
            turn_id: "t-1".to_string(),
            outcome: Outcome::Completed,
            timing: Timing {
                seconds: Some(12),
                tokens: Some(3_400),
                credits: None,
            },
        },
        Event::StreamClosed {
            outcome: Outcome::Completed,
        },
    ]
}

/// The stream behind `EDGE_CASES`: absent `turn_id`, escapes, non-ascii, control characters, empty
/// strings, empty `args`, and the enum spellings the happy path never reaches.
fn edge_cases() -> Vec<Event> {
    vec![
        Event::Log {
            turn_id: None,
            level: LogLevel::Warn,
            message: "retry in 2s".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: "qu\"ote".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: "path\\to\\file".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: "café à ơ".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: "tab\there".to_string(),
        },
        Event::TextDelta {
            turn_id: "t-2".to_string(),
            text: String::new(),
        },
        Event::ToolCall {
            turn_id: "t-2".to_string(),
            call_id: "c-8".to_string(),
            tool: "noop".to_string(),
            args: serde_json::from_str("{}").expect("args parse"),
        },
        Event::ToolResult {
            turn_id: "t-2".to_string(),
            call_id: "c-8".to_string(),
            tool: "noop".to_string(),
            status: ToolStatus::Interrupted,
            summary: "user stopped".to_string(),
        },
        decision(Some("t-2"), "card-u3", "u3", Verdict::Denied),
        decision(Some("t-2"), "card-u4", "u4", Verdict::Blocked),
        decision(Some("t-2"), "card-u2", "u2", Verdict::VoidRevision),
        decision(Some("t-2"), "card-u3", "u3", Verdict::OutsideScope),
        // A card nobody decided: the answer arrives before the turn it gates, so there is no turn yet.
        decision(None, "card-u4", "u4", Verdict::Undecided),
        decision(Some("t-2"), "card-u2", "u2", Verdict::EnvNotGranted),
        Event::Log {
            turn_id: Some("t-2".to_string()),
            level: LogLevel::Error,
            message: "stream failed".to_string(),
        },
        Event::TurnFinished {
            turn_id: "t-2".to_string(),
            outcome: Outcome::Cancelled,
            timing: Timing::default(),
        },
        Event::StreamClosed {
            outcome: Outcome::Failed,
        },
    ]
}

fn encode_stream(events: &[Event]) -> String {
    events
        .iter()
        .map(|event| encode_line(event).expect("event encodes"))
        .map(|bytes| String::from_utf8(bytes).expect("frames are utf-8"))
        .collect()
}

fn write_fixture(name: &str, bytes: &str) {
    let path = fixture_dir().join(name);
    fs::write(&path, bytes).unwrap_or_else(|why| panic!("{} writable: {why}", path.display()));
}

fn golden_module(goldens: &[(&str, &str, &str)]) -> String {
    let mut text = String::from(GOLDEN_HEADER);
    for (name, doc, body) in goldens {
        text.push_str(&format!("/// {doc}\npub const {name}: &str = concat!(\n"));
        for line in body.lines() {
            text.push_str(&format!("    {:?},\n", format!("{line}\n")));
        }
        text.push_str(");\n\n");
    }
    // A blank line at end of file is what rustfmt removes, and the gate checks formatting, so the
    // generator ends the module with a single newline.
    text.truncate(text.trim_end_matches('\n').len() + 1);
    text
}

const GOLDEN_HEADER: &str = concat!(
    "// Generated by `FELINUM_ACCEPT_GOLDENS=1 cargo test -p protocol --test golden_bytes`.\n",
    "//! Byte-exact golden frames for every event variant. `fixtures/protocol/*.ndjson` carries the\n",
    "//! same bytes, and `tests/golden_bytes.rs` compares the pair against what the encoder emits, so\n",
    "//! the three cannot drift apart silently.\n",
    "//!\n",
    "//! A constant with no fixture line is a test failure, and so is a fixture line with no constant.\n",
    "//! The gate runs this through its `rust-tests` check, so one flipped byte turns the gate red.\n",
    "//! Accepting a new golden is a wire-compatibility decision: review the diff, never edit this\n",
    "//! file by hand.\n",
    "//!\n",
    "//! Field order follows the declaration order in `event.rs`; `v` comes first because `Frame`\n",
    "//! declares it before the flattened event.\n\n",
);

fn accept_mode() -> bool {
    std::env::var("FELINUM_ACCEPT_GOLDENS").is_ok_and(|value| value == "1")
}

/// The whole generated module, from the same table accept mode writes with. `golden_rs_is_generator_output`
/// holds the committed file to it, so a header line cannot claim an enforcement that was never built.
fn generated_module(happy: &str, edge: &str) -> String {
    golden_module(&[
        (
            "HAPPY_PATH",
            "A whole session: a stream, one turn, text, a tool call and its result, and the two closes.",
            happy,
        ),
        (
            "EDGE_CASES",
            "Absent `turn_id`, escapes, non-ascii text, a control character, empty strings and the enum spellings the happy path never reaches.",
            edge,
        ),
    ])
}

#[test]
fn golden_rs_is_generator_output() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/golden.rs");
    let on_disk = fs::read_to_string(&path)
        .unwrap_or_else(|why| panic!("{} readable: {why}", path.display()));
    assert_eq!(
        on_disk,
        generated_module(&encode_stream(&happy_path()), &encode_stream(&edge_cases())),
        "protocol/src/golden.rs was edited by hand: regenerate it with FELINUM_ACCEPT_GOLDENS=1"
    );
}

#[test]
fn golden_files_match_the_encoder_byte_for_byte() {
    if accept_mode() {
        let happy = encode_stream(&happy_path());
        let edge = encode_stream(&edge_cases());
        write_fixture("happy-path.ndjson", &happy);
        write_fixture("edge-cases.ndjson", &edge);
        write_fixture(
            "schema-v1-frame.ndjson",
            &encode_line(&Event::StreamOpen {
                schema_version: SCHEMA_VERSION,
                workspace: "felinum".to_string(),
                backend: "acp:opencode".to_string(),
            })
            .map(|bytes| String::from_utf8(bytes).expect("frames are utf-8"))
            .expect("event encodes"),
        );
        fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/golden.rs"),
            generated_module(&happy, &edge),
        )
        .expect("golden.rs writable");
        panic!("goldens accepted and rewritten; the diff is the wire decision");
    }
    assert_eq!(
        HAPPY_PATH,
        read_fixture("happy-path.ndjson"),
        "happy-path bytes drifted from protocol::golden::HAPPY_PATH"
    );
    assert_eq!(
        EDGE_CASES,
        read_fixture("edge-cases.ndjson"),
        "edge-cases bytes drifted from protocol::golden::EDGE_CASES"
    );
    assert_eq!(
        encode_stream(&happy_path()),
        HAPPY_PATH,
        "the encoder no longer emits HAPPY_PATH"
    );
    assert_eq!(
        encode_stream(&edge_cases()),
        EDGE_CASES,
        "the encoder no longer emits EDGE_CASES"
    );
}

#[test]
fn every_golden_frame_decodes_back_to_the_event_it_came_from() {
    for (golden, events) in [(HAPPY_PATH, happy_path()), (EDGE_CASES, edge_cases())] {
        let decoded = decode_all(golden.as_bytes()).expect("golden stream decodes");
        assert_eq!(
            decoded, events,
            "a golden frame no longer means the same event"
        );
    }
}

#[test]
fn every_event_variant_and_enum_spelling_appears_in_a_golden() {
    let wire = format!("{HAPPY_PATH}{EDGE_CASES}");
    for name in [
        "stream_open",
        "turn_started",
        "text_delta",
        "tool_call",
        "tool_result",
        "handoff_decision",
        "log",
        "turn_finished",
        "stream_closed",
    ] {
        assert!(
            wire.contains(&format!("\"type\":\"{name}\"")),
            "variant `{name}` has no golden frame"
        );
    }
    for spelling in [
        "\"status\":\"completed\"",
        "\"status\":\"interrupted\"",
        "\"level\":\"info\"",
        "\"level\":\"warn\"",
        "\"level\":\"error\"",
        "\"outcome\":\"completed\"",
        "\"outcome\":\"cancelled\"",
        "\"outcome\":\"failed\"",
        "\"timing\":{\"seconds\":12,\"tokens\":3400,\"credits\":null}",
        "\"timing\":{\"seconds\":null,\"tokens\":null,\"credits\":null}",
        "\"verdict\":\"approved_revision\"",
        "\"verdict\":\"denied\"",
        "\"verdict\":\"blocked\"",
        "\"verdict\":\"void_revision\"",
        "\"verdict\":\"outside_scope\"",
        "\"verdict\":\"undecided\"",
        "\"verdict\":\"env_not_granted\"",
    ] {
        assert!(
            wire.contains(spelling),
            "enum spelling {spelling} has no golden frame"
        );
    }
}

#[test]
fn the_standalone_frame_fixture_is_one_valid_frame() {
    let bytes = read_fixture("schema-v1-frame.ndjson");
    assert_eq!(bytes.lines().count(), 1, "one frame per fixture line");
    let events = decode_all(bytes.as_bytes()).expect("frame decodes");
    assert_eq!(
        events,
        vec![Event::StreamOpen {
            schema_version: SCHEMA_VERSION,
            workspace: "felinum".to_string(),
            backend: "acp:opencode".to_string(),
        }]
    );
}

#[test]
fn a_frame_is_refused_when_the_version_is_flipped_inside_the_bytes() {
    let one_line = HAPPY_PATH.lines().next().expect("golden has a frame");
    let flipped = one_line.replace("\"v\":1", "\"v\":2");
    let error = decode_all(format!("{flipped}\n").as_bytes())
        .expect_err("a bumped version must not decode");
    assert!(
        error.to_string().contains("schema 2"),
        "the refusal should name the version: {error}"
    );
}

#[test]
fn a_field_name_changed_inside_the_golden_bytes_is_refused() {
    let one_line = HAPPY_PATH
        .lines()
        .find(|line| line.contains("turn_finished"))
        .expect("golden has a turn_finished frame");
    let renamed = one_line.replace("\"outcome\"", "\"result\"");
    let error =
        decode_all(format!("{renamed}\n").as_bytes()).expect_err("a renamed field must not decode");
    assert!(
        error.to_string().contains("outcome"),
        "the refusal should name the missing field: {error}"
    );
}

#[test]
fn a_single_flipped_byte_in_a_golden_breaks_the_parity() {
    let golden = HAPPY_PATH
        .lines()
        .find(|line| line.contains("turn_started"))
        .expect("golden has a turn_started frame");
    let decoded = decode_all(format!("{golden}\n").as_bytes())
        .unwrap_or_else(|why| panic!("the pinned frame must decode: {why}"));
    assert_eq!(
        decoded,
        vec![Event::TurnStarted {
            turn_id: "t-1".to_string()
        }]
    );
    // One byte flipped inside a value: the frame still parses, so only byte-exactness can catch it.
    let flipped = golden.replace("t-1", "t-7");
    assert_eq!(
        flipped.len(),
        golden.len(),
        "the flip must change a byte, not a length"
    );
    let mutated = decode_all(format!("{flipped}\n").as_bytes())
        .unwrap_or_else(|why| panic!("the flipped frame still parses: {why}"));
    assert_ne!(
        mutated, decoded,
        "a flipped byte was read as the same event"
    );
    assert_ne!(
        HAPPY_PATH,
        HAPPY_PATH.replace("t-1", "t-7"),
        "the golden table no longer pins the byte that changed"
    );
    let fixture = read_fixture("happy-path.ndjson");
    assert_eq!(
        fixture, HAPPY_PATH,
        "a byte that differs between fixture and golden slipped through"
    );
    assert_ne!(
        fixture.replace("t-1", "t-7"),
        HAPPY_PATH,
        "a flipped byte in the fixture file slipped through"
    );
}

#[test]
fn flipping_a_byte_in_any_fixture_line_breaks_parity() {
    for (name, golden) in [
        ("happy-path.ndjson", HAPPY_PATH),
        ("edge-cases.ndjson", EDGE_CASES),
    ] {
        let fixture = read_fixture(name);
        assert_eq!(fixture, golden, "{name} drifted");
        let mut lines: Vec<String> = fixture.lines().map(str::to_string).collect();
        let last = lines.len() - 1;
        lines[last].push('x');
        let tampered = format!("{}\n", lines.join("\n"));
        assert_ne!(
            tampered, golden,
            "{name} gained a byte and parity still held"
        );
    }
}

#[test]
fn the_frame_wrapper_keeps_the_version_beside_the_flattened_event() {
    let json = serde_json::to_string(&Frame {
        v: SCHEMA_VERSION,
        event: &Event::TurnStarted {
            turn_id: "t-9".to_string(),
        },
    })
    .expect("frame serializes");
    assert_eq!(json, r#"{"v":1,"type":"turn_started","turn_id":"t-9"}"#);
}
