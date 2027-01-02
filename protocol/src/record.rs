//! The session record: what one run block leaves behind, declared before any backend has to answer
//! for it. A row of the store has to say which work-unit ran, under which claim, what it cost and
//! what it said — the questions `memory`, history and a recall search ask afterwards.
//!
//! The shape is stated here rather than in a `CREATE TABLE` because the sidecar writes it and the
//! renderer reads it: a field invented on one side only shows up when the store is already on disk.

use serde::{Deserialize, Serialize};

use crate::event::Outcome;
use crate::handoff::{
    Egress, HandoffError, Jail, Lane, Lease, LeaseMode, check_lane_flags, check_relative_path,
};
use crate::ndjson;
use crate::ndjson::{DecodeError, EncodeError};

/// What a run block spent, measured after the fact. The arms mirror `CostCap` one for one so a cap and
/// its measurement read the same way: an arm stays null when the backend reported nothing for it,
/// which is a different fact from a measured zero, and an all-null `Timing` is how a turn that reported
/// nothing at all is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub seconds: Option<u64>,
    pub tokens: Option<u64>,
    pub credits: Option<u64>,
}

/// One run block as the store and the sidebar see it.
///
/// A turn that came out of an approved plan carries the unit it ran and the claim it held; a solo turn
/// carries neither, and says so with `null` rather than with an empty string, so a search can tell the
/// two apart. Which handoff card granted that claim is a join through the unit, not a second copy of
/// the same fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub record_id: String,
    /// The stream this block belongs to: one session, many turns.
    pub session_id: String,
    pub turn_id: String,
    pub unit_id: Option<String>,
    /// Spelled the way a stream opens it, so a record and the frame it came from name the same backend.
    pub backend: String,
    pub lane: Lane,
    pub jail: Jail,
    pub egress: Egress,
    pub lease: Option<Lease>,
    pub outcome: Outcome,
    pub timing: Timing,
    /// The turn's own text, which is what a full-text search matches on. Empty means the turn said
    /// nothing, which happens on a cancelled run and is not a refusal.
    pub body: String,
}

impl SessionRecord {
    pub fn encode(&self) -> Result<Vec<u8>, EncodeError> {
        ndjson::encode_frame(self)
    }

    pub fn decode(line: &str) -> Result<Self, DecodeError> {
        ndjson::decode_frame(line)
    }

    /// Refuse a record that would leave a later reader guessing which turn it describes. The lane
    /// flags and the claim are checked by the handoff's own rules, so a record cannot be laxer about
    /// them than the card that produced it.
    pub fn validate(&self) -> Result<(), RecordError> {
        for (field, value) in [
            ("record_id", &self.record_id),
            ("session_id", &self.session_id),
            ("turn_id", &self.turn_id),
            ("backend", &self.backend),
        ] {
            if value.is_empty() {
                return Err(RecordError::EmptyField(field));
            }
        }
        if self.unit_id.as_ref().is_some_and(String::is_empty) {
            return Err(RecordError::EmptyField("unit_id"));
        }
        check_lane_flags(self.lane, self.jail, self.egress).map_err(RecordError::Trust)?;
        if let Some(lease) = &self.lease {
            if lease.mode == LeaseMode::SingleWriter && lease.paths.is_empty() {
                return Err(RecordError::Trust(HandoffError::EmptyLease));
            }
            for path in &lease.paths {
                check_relative_path(path).map_err(RecordError::Trust)?;
            }
        }
        Ok(())
    }
}

/// Why a run block does not belong in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    EmptyField(&'static str),
    /// A claim or a lane flag that the handoff rules already refuse. The message is theirs, so the
    /// law reads the same whichever object it is read off.
    Trust(HandoffError),
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(
                f,
                "`{field}` is empty: a record states what ran, it does not leave it out"
            ),
            Self::Trust(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for RecordError {}

#[cfg(test)]
mod tests {
    use crate::event::Outcome;
    use crate::handoff::{Egress, HandoffError, Jail, Lane, Lease, LeaseMode, flags_for};
    use crate::ndjson::DecodeError;
    use crate::record::{RecordError, SessionRecord, Timing};

    fn measured() -> Timing {
        Timing {
            seconds: Some(12),
            tokens: Some(3_400),
            credits: None,
        }
    }

    /// A record that satisfies every rule, so each test can break exactly one.
    fn sample() -> SessionRecord {
        SessionRecord {
            record_id: "r-1".to_string(),
            session_id: "s-9".to_string(),
            turn_id: "t-1".to_string(),
            unit_id: Some("u-1".to_string()),
            backend: "acp:opencode".to_string(),
            lane: Lane::External,
            jail: Jail::NonEnforced,
            egress: Egress::ProviderManaged,
            lease: Some(Lease {
                mode: LeaseMode::SingleWriter,
                paths: vec!["protocol/src/record.rs".to_string()],
            }),
            outcome: Outcome::Completed,
            timing: measured(),
            body: "Đã vá schema, đang chạy gate.".to_string(),
        }
    }

    fn wire(record: &SessionRecord) -> String {
        let bytes = record.encode().expect("record encodes");
        String::from_utf8(bytes).expect("a frame is utf-8")
    }

    #[test]
    fn the_sample_record_is_valid_before_anything_is_broken() {
        assert_eq!(sample().validate(), Ok(()));
    }

    #[test]
    fn a_record_is_exactly_one_frame_and_reads_back() {
        let json = wire(&sample());
        assert!(json.starts_with(r#"{"v":1,"record_id":"r-1","#), "{json}");
        assert_eq!(json.matches('\n').count(), 1, "one frame per record");
        assert_eq!(
            SessionRecord::decode(&json).expect("the frame parses back"),
            sample()
        );
    }

    #[test]
    fn one_frame_answers_the_work_unit_the_lease_and_the_cost() {
        let json = wire(&sample());
        for key in [
            "\"unit_id\":\"u-1\"",
            "\"lease\":{\"mode\":\"single_writer\",\"paths\":[\"protocol/src/record.rs\"]}",
            "\"timing\":{\"seconds\":12,\"tokens\":3400,\"credits\":null}",
        ] {
            assert!(json.contains(key), "record is missing {key}: {json}");
        }
    }

    #[test]
    fn a_record_refuses_a_schema_it_does_not_speak() {
        let stale = wire(&sample()).replace(r#""v":1,"#, r#""v":2,"#);
        assert_eq!(
            SessionRecord::decode(&stale),
            Err(DecodeError::UnsupportedSchema { line: 1, found: 2 })
        );
    }

    /// What a frame may leave out and what it may not. A field that always carries an answer is required,
    /// so a half-written frame is refused instead of read as a turn that never ran. A misspelled key is
    /// refused where the schema can see it: a required name going missing, and inside `timing`, which is a
    /// nested value and so can carry serde's own unknown-field check.
    ///
    /// The remaining gap is stated rather than papered over. `Frame` flattens the record, and serde cannot
    /// reject an unknown key of a flattened struct, so a misspelled `unit_id` or `lease` reads as a turn
    /// with no unit and no claim — a legal answer, invisible to `validate`. The frame's own writer emits
    /// every key and the golden bytes pin them, so the gap only opens for a hand-written or foreign frame;
    /// a strict key list belongs with the row that writes the store.
    #[test]
    fn a_frame_that_drops_an_answer_is_refused_before_it_is_guessed() {
        let json = wire(&sample());
        let no_cost = json.replace(
            r#","timing":{"seconds":12,"tokens":3400,"credits":null}"#,
            "",
        );
        let err = SessionRecord::decode(&no_cost).expect_err("`timing` is not optional");
        assert!(
            err.to_string().contains("missing field `timing`"),
            "the refusal should name the field: {err}"
        );

        let mut solo = sample();
        solo.unit_id = None;
        let without_unit = json.replace(r#""unit_id":"u-1","#, "");
        assert_eq!(
            SessionRecord::decode(&without_unit).expect("an absent unit id is a solo turn"),
            solo,
            "absence of an optional answer was read as something other than no answer"
        );

        for (name, broken) in [
            (
                "a record key",
                json.replace(r#""turn_id""#, r#""turn_idd""#),
            ),
            (
                "a cost arm",
                json.replace(r#""tokens":3400"#, r#""token":3400"#),
            ),
            (
                "a lease field",
                json.replace(r#""mode":"single_writer""#, r#""modes":"x""#),
            ),
        ] {
            assert!(
                matches!(
                    SessionRecord::decode(&broken),
                    Err(DecodeError::Malformed { .. })
                ),
                "{name} was read as a valid record: {broken}"
            );
        }
    }

    #[test]
    fn a_timing_that_reported_nothing_is_nulls_not_zeroes() {
        let silent = Timing::default();
        assert_eq!(
            serde_json::to_string(&silent).expect("timing serializes"),
            r#"{"seconds":null,"tokens":null,"credits":null}"#
        );
        let zero = Timing {
            seconds: Some(0),
            tokens: Some(0),
            credits: Some(0),
        };
        assert_ne!(zero, silent, "a measured zero is not an unmeasured turn");
    }

    #[test]
    fn a_solo_native_record_holds_no_unit_and_no_claim() {
        let record = SessionRecord {
            record_id: "r-2".to_string(),
            session_id: "s-9".to_string(),
            turn_id: "t-2".to_string(),
            unit_id: None,
            backend: "llama.cpp".to_string(),
            lane: Lane::Native,
            jail: Jail::Enforced,
            egress: Egress::SidecarResolved,
            lease: None,
            outcome: Outcome::Cancelled,
            timing: Timing::default(),
            body: String::new(),
        };
        assert_eq!(record.validate(), Ok(()));
        let json = wire(&record);
        assert!(json.contains(r#""unit_id":null"#), "{json}");
        assert!(json.contains(r#""lease":null"#), "{json}");
        assert!(
            json.contains(r#""timing":{"seconds":null,"tokens":null,"credits":null}"#),
            "{json}"
        );
    }

    #[test]
    fn every_identity_a_search_needs_has_to_be_named() {
        for field in ["record_id", "session_id", "turn_id", "backend"] {
            let mut record = sample();
            match field {
                "record_id" => record.record_id.clear(),
                "session_id" => record.session_id.clear(),
                "turn_id" => record.turn_id.clear(),
                _ => record.backend.clear(),
            }
            assert_eq!(record.validate(), Err(RecordError::EmptyField(field)));
        }
    }

    #[test]
    fn a_present_field_is_never_empty() {
        let mut record = sample();
        record.unit_id = Some(String::new());
        assert_eq!(record.validate(), Err(RecordError::EmptyField("unit_id")));
    }

    #[test]
    fn a_record_that_disagrees_with_its_lane_is_refused_by_the_cards_own_rule() {
        let mut record = sample();
        record.jail = Jail::Enforced;
        assert_eq!(
            record.validate(),
            Err(RecordError::Trust(HandoffError::JailFlagMismatch {
                lane: "external",
                expected: "non-enforced",
                found: "enforced",
            }))
        );
        let mut record = sample();
        record.egress = Egress::SidecarResolved;
        assert_eq!(
            record.validate(),
            Err(RecordError::Trust(HandoffError::EgressFlagMismatch {
                lane: "external",
                expected: "provider-managed",
                found: "sidecar-resolved",
            }))
        );
    }

    #[test]
    fn the_lane_flags_are_one_rule_shared_by_cards_and_records() {
        for lane in [Lane::Native, Lane::External] {
            let (jail, egress) = flags_for(lane);
            let mut record = sample();
            record.lane = lane;
            record.jail = jail;
            record.egress = egress;
            assert_eq!(record.validate(), Ok(()), "{lane} flags do not round-trip");
        }
    }

    #[test]
    fn a_record_claim_stays_relative_and_claims_something() {
        for path in ["/etc/passwd", "~/secrets", "../outside.rs", "C:\\dev\\app"] {
            let mut record = sample();
            record.lease = Some(Lease {
                mode: LeaseMode::SingleWriter,
                paths: vec![path.to_string()],
            });
            assert!(
                matches!(
                    record.validate(),
                    Err(RecordError::Trust(HandoffError::AbsolutePath { .. }))
                        | Err(RecordError::Trust(HandoffError::ParentTraversal { .. }))
                ),
                "`{path}` was accepted as a record claim"
            );
        }

        let mut record = sample();
        record.lease = Some(Lease {
            mode: LeaseMode::SingleWriter,
            paths: vec![],
        });
        assert_eq!(
            record.validate(),
            Err(RecordError::Trust(HandoffError::EmptyLease))
        );
    }

    #[test]
    fn a_read_only_claim_over_no_path_is_the_honest_shape_of_a_read_turn() {
        let mut record = sample();
        record.lease = Some(Lease {
            mode: LeaseMode::ReadOnly,
            paths: vec![],
        });
        assert_eq!(record.validate(), Ok(()));
    }

    #[test]
    fn a_rejection_names_the_field_the_writer_has_to_fill() {
        let mut record = sample();
        record.turn_id.clear();
        assert_eq!(
            record.validate().unwrap_err().to_string(),
            "`turn_id` is empty: a record states what ran, it does not leave it out"
        );

        let mut record = sample();
        record.lane = Lane::Native;
        assert_eq!(
            record.validate().unwrap_err().to_string(),
            "the native lane carries jail `non-enforced`, expected `enforced`"
        );
    }
}
