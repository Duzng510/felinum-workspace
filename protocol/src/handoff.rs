//! A handoff as a declared object rather than a paragraph. One card states the target CLI, the scope
//! it may touch, the lease it claims, the environment its child receives, the ceiling it runs under
//! and the lane it is trusted in; the plan revision it cites is what makes that set reviewable.
//!
//! Nothing here grants or revokes anything. Enforcement sits in the single-writer lease gate and the
//! tool plane; this module decides only what a handoff has to say out loud, and refuses a card that
//! leaves one of those fields to be inferred.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::ndjson;
use crate::ndjson::{DecodeError, EncodeError};

/// The object a handoff puts on the wire. A card and the plan it was approved under carry a `type`
/// tag so a reader never infers which one it is holding from the fields it happens to see.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum HandoffObject {
    #[serde(rename = "handoff_card")]
    Card(HandoffCard),
    #[serde(rename = "team_plan")]
    Plan(TeamPlanDag),
}

impl HandoffObject {
    /// Exactly one newline-terminated frame per handoff.
    pub fn encode(&self) -> Result<Vec<u8>, EncodeError> {
        ndjson::encode_frame(self)
    }

    /// Read one handoff frame back. An unknown schema version is refused before the payload is
    /// decoded, the same way an event frame is.
    pub fn decode(line: &str) -> Result<Self, DecodeError> {
        ndjson::decode_frame(line)
    }
}

/// Everything one work unit asks for, in one object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffCard {
    /// Identifies this handoff in the session record.
    pub card_id: String,
    /// The plan node being handed off. Approval is granted at node level, never per tool call.
    pub unit_id: String,
    /// Revision hash of the approved plan `unit_id` belongs to. A card cannot carry approval of its
    /// own, so this is a citation and the plan is the thing checked against it.
    pub plan_revision: String,
    /// Target CLI, spelled the way a stream opens it: `acp:<id>` for a shared protocol, a preset id
    /// for the ones that speak their own.
    pub backend: String,
    pub lane: Lane,
    /// Written on the card instead of derived from `lane`, so a consumer that only reads the flags
    /// still learns what is not being enforced.
    pub jail: Jail,
    pub egress: Egress,
    pub scope: Scope,
    pub lease: Lease,
    /// Variable *names* the child receives. A value never rides the wire: the supervisor resolves
    /// each name, so no card can hand a credential to a CLI.
    pub env_allowlist: Vec<String>,
    pub cap: CostCap,
}

/// Which side of the bridge the work runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    /// A process this sidecar spawns and confines.
    Native,
    /// Another vendor's CLI doing the real work: this side hands over, it does not contain.
    External,
}

/// Whether a path jail backs the write surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Jail {
    Enforced,
    NonEnforced,
}

/// Who the child's outbound traffic belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Egress {
    /// The sidecar dials, so resolve-once and the egress table apply.
    SidecarResolved,
    /// The vendor CLI dials with its own credentials, past this repo's policy.
    ProviderManaged,
}

/// What the unit may touch. Paths are workspace-relative; the jail is what keeps a relative path
/// inside the workspace, and a card that names an absolute one is refused before that question is
/// ever reached.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Scope {
    /// The write surface. This is what a single-writer lease is claimed on.
    pub write: Vec<String>,
    /// The context the plan was built on: files and directories the unit reads.
    pub read: Vec<String>,
}

/// The claim attached to a handoff. Its holder is the card's `unit_id`; a lease names paths, not a
/// person. Granting, expiring and recovering a claim are the lease gate's decision, which is why no
/// lifetime appears here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub mode: LeaseMode,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaseMode {
    /// No other live unit may hold any path in this claim.
    SingleWriter,
    /// Reads only, which is what lets several units share a path. Declaring this mode on a card with
    /// write scope is a refusal: a write that runs unleased is the failure this whole type exists to
    /// catch.
    ReadOnly,
}

/// Ceilings a unit runs under. Protocol carries numbers, it does not supply them: an unset arm means
/// this card caps nothing, and a card with no arm set states no ceiling at all, which is a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CostCap {
    pub seconds: Option<u64>,
    pub tokens: Option<u64>,
    pub credits: Option<u64>,
}

impl CostCap {
    pub fn is_unset(&self) -> bool {
        self.seconds.is_none() && self.tokens.is_none() && self.credits.is_none()
    }
}

/// The approved plan a set of cards hangs off. One revision hash covers every node in it, which is
/// what makes a batch approval at this level mean something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamPlanDag {
    pub plan_id: String,
    /// Hash of the plan text the owner approved. Editing the plan changes this and voids every card
    /// citing the old value.
    pub revision: String,
    pub units: Vec<PlanUnit>,
}

/// One node: work that can be handed off on its own once its dependencies are done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanUnit {
    pub unit_id: String,
    /// Display text for the reviewer. The scope below, not this string, is what a card is measured
    /// against.
    pub objective: String,
    pub depends_on: Vec<String>,
    /// The widest scope the approved revision covers for this unit. A card may claim less; it may not
    /// claim more.
    pub scope: Scope,
}

impl TeamPlanDag {
    pub fn unit(&self, unit_id: &str) -> Option<&PlanUnit> {
        self.units.iter().find(|unit| unit.unit_id == unit_id)
    }

    /// The revision these bytes prove: `sha256:` plus the hex digest of `plan_id` and `units` in the
    /// order the wire frames them. A plan-level approval only says something if the plan it approves can
    /// be recognised again afterwards, so the owner stamps this digest instead of typing a label.
    pub fn digest(&self) -> String {
        let body = serde_json::json!({
            "plan_id": self.plan_id,
            "units": &self.units,
        });
        format!(
            "sha256:{}",
            crate::sha256::sha256_hex(body.to_string().as_bytes())
        )
    }

    /// The units in the order they may run: each one after everything it waits for, ties broken by
    /// `unit_id` so two builds of one plan offer the owner the same batch. A cycle has no order, and the
    /// units caught in it are named.
    pub fn order(&self) -> Result<Vec<String>, HandoffError> {
        let mut settled: Vec<String> = Vec::with_capacity(self.units.len());
        let mut remaining: Vec<&PlanUnit> = self.units.iter().collect();
        while !remaining.is_empty() {
            let mut ready: Vec<&PlanUnit> = remaining
                .iter()
                .copied()
                .filter(|unit| {
                    unit.depends_on
                        .iter()
                        .all(|dep| settled.iter().any(|done| done == dep))
                })
                .collect();
            if ready.is_empty() {
                let mut stuck: Vec<String> =
                    remaining.iter().map(|unit| unit.unit_id.clone()).collect();
                stuck.sort();
                return Err(HandoffError::DependencyCycle { unit_ids: stuck });
            }
            ready.sort_by(|a, b| a.unit_id.cmp(&b.unit_id));
            for unit in ready {
                settled.push(unit.unit_id.clone());
            }
            remaining.retain(|unit| !settled.contains(&unit.unit_id));
        }
        Ok(settled)
    }

    /// Does the plan hold together: named nodes, edges that point at nodes that exist, no cycle, and a
    /// revision the plan's own bytes prove.
    pub fn validate(&self) -> Result<(), HandoffError> {
        if self.plan_id.is_empty() {
            return Err(HandoffError::EmptyField("plan_id"));
        }
        if self.revision.is_empty() {
            return Err(HandoffError::EmptyField("revision"));
        }
        if self.units.is_empty() {
            return Err(HandoffError::EmptyPlan);
        }
        let mut ids: Vec<&str> = Vec::with_capacity(self.units.len());
        for unit in &self.units {
            if unit.unit_id.is_empty() {
                return Err(HandoffError::EmptyField("unit_id"));
            }
            if ids.contains(&unit.unit_id.as_str()) {
                return Err(HandoffError::DuplicateUnit {
                    unit_id: unit.unit_id.clone(),
                });
            }
            ids.push(unit.unit_id.as_str());
        }
        for unit in &self.units {
            for dependency in &unit.depends_on {
                if !ids.contains(&dependency.as_str()) {
                    return Err(HandoffError::UnknownDependency {
                        unit_id: unit.unit_id.clone(),
                        depends_on: dependency.clone(),
                    });
                }
            }
            if unit.scope.write.is_empty() && unit.scope.read.is_empty() {
                return Err(HandoffError::EmptyScope);
            }
            for path in unit.scope.write.iter().chain(unit.scope.read.iter()) {
                check_relative_path(path)?;
            }
        }
        self.order()?;
        // Last, because a plan with a broken edge has no digest worth comparing yet: the reviewer fixes
        // the graph first and the stamp second.
        let digest = self.digest();
        if self.revision != digest {
            return Err(HandoffError::RevisionNotDerived {
                stated: self.revision.clone(),
                digest,
            });
        }
        Ok(())
    }

    /// Is this card inside the approved revision? Coverage is exact: a card that reaches past its
    /// unit is not quietly widened, the unit is re-planned and the owner is asked again.
    pub fn covers(&self, card: &HandoffCard) -> Result<(), HandoffError> {
        let unit = self
            .unit(&card.unit_id)
            .ok_or_else(|| HandoffError::UnknownUnit {
                unit_id: card.unit_id.clone(),
            })?;
        if self.revision != card.plan_revision {
            return Err(HandoffError::RevisionMismatch {
                unit_id: card.unit_id.clone(),
                card_revision: card.plan_revision.clone(),
                plan_revision: self.revision.clone(),
            });
        }
        let outside = card
            .scope
            .write
            .iter()
            .chain(card.scope.read.iter())
            .filter(|path| !unit.scope.write.contains(path) && !unit.scope.read.contains(path))
            .cloned()
            .collect::<Vec<String>>();
        if outside.is_empty() {
            Ok(())
        } else {
            Err(HandoffError::ScopeOutsidePlan {
                unit_id: card.unit_id.clone(),
                paths: outside,
            })
        }
    }
}

impl HandoffCard {
    /// Refuse a card that would leave a reader guessing. Every arm of `HandoffError` names a field on
    /// this struct, so a rejection is always about something the card got wrong.
    pub fn validate(&self) -> Result<(), HandoffError> {
        for (field, value) in [
            ("card_id", &self.card_id),
            ("unit_id", &self.unit_id),
            ("plan_revision", &self.plan_revision),
            ("backend", &self.backend),
        ] {
            if value.is_empty() {
                return Err(HandoffError::EmptyField(field));
            }
        }
        if self.scope.write.is_empty() && self.scope.read.is_empty() {
            return Err(HandoffError::EmptyScope);
        }
        for path in self.scope.write.iter().chain(self.scope.read.iter()) {
            check_relative_path(path)?;
        }
        for path in &self.lease.paths {
            check_relative_path(path)?;
        }
        self.validate_lease()?;
        for entry in &self.env_allowlist {
            check_env_name(entry)?;
        }
        if self.cap.is_unset() {
            return Err(HandoffError::NoCostCeiling);
        }
        self.validate_lane()?;
        Ok(())
    }

    /// A write must be leased, a lease must sit inside the scope it is a claim on, and a read-only
    /// claim cannot be carrying write paths.
    fn validate_lease(&self) -> Result<(), HandoffError> {
        match self.lease.mode {
            LeaseMode::SingleWriter => {
                if self.lease.paths.is_empty() {
                    return Err(HandoffError::EmptyLease);
                }
                let outside = self
                    .lease
                    .paths
                    .iter()
                    .filter(|path| !self.scope.write.contains(path))
                    .cloned()
                    .collect::<Vec<String>>();
                if outside.is_empty() {
                    Ok(())
                } else {
                    Err(HandoffError::LeaseOutsideWriteScope { paths: outside })
                }
            }
            LeaseMode::ReadOnly => {
                if !self.scope.write.is_empty() {
                    return Err(HandoffError::WriteWithoutLease {
                        paths: self.scope.write.clone(),
                    });
                }
                let outside = self
                    .lease
                    .paths
                    .iter()
                    .filter(|path| !self.scope.read.contains(path))
                    .cloned()
                    .collect::<Vec<String>>();
                if outside.is_empty() {
                    Ok(())
                } else {
                    Err(HandoffError::LeaseOutsideReadScope { paths: outside })
                }
            }
        }
    }

    fn validate_lane(&self) -> Result<(), HandoffError> {
        check_lane_flags(self.lane, self.jail, self.egress)
    }
}

/// The trust flags a lane carries. A card states them instead of deriving them so a reader that only
/// sees the flags learns what is not being enforced; this is the one answer both a card and a session
/// record are measured against.
pub(crate) fn flags_for(lane: Lane) -> (Jail, Egress) {
    match lane {
        Lane::Native => (Jail::Enforced, Egress::SidecarResolved),
        Lane::External => (Jail::NonEnforced, Egress::ProviderManaged),
    }
}

pub(crate) fn check_lane_flags(lane: Lane, jail: Jail, egress: Egress) -> Result<(), HandoffError> {
    let (want_jail, want_egress) = flags_for(lane);
    if jail != want_jail {
        return Err(HandoffError::JailFlagMismatch {
            lane: lane.as_str(),
            expected: want_jail.as_str(),
            found: jail.as_str(),
        });
    }
    if egress != want_egress {
        return Err(HandoffError::EgressFlagMismatch {
            lane: lane.as_str(),
            expected: want_egress.as_str(),
            found: egress.as_str(),
        });
    }
    Ok(())
}

/// A scope path stays inside the workspace: relative, no parent step, and no absolute or home prefix
/// (a `\` is a pasted machine path, not a segment, on a Linux-only repo).
pub(crate) fn check_relative_path(path: &str) -> Result<(), HandoffError> {
    if path.is_empty() {
        return Err(HandoffError::EmptyField("scope path"));
    }
    if path.starts_with('/') || path.starts_with('~') || path.contains('\\') {
        return Err(HandoffError::AbsolutePath {
            path: path.to_string(),
        });
    }
    if path.split('/').any(|segment| segment == "..") {
        return Err(HandoffError::ParentTraversal {
            path: path.to_string(),
        });
    }
    Ok(())
}

/// An environment entry is a variable name. Anything else is a value, a path or a shell fragment
/// trying to cross the bridge under the name of an allowlist.
fn check_env_name(entry: &str) -> Result<(), HandoffError> {
    let mut chars = entry.chars();
    let named = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if named {
        Ok(())
    } else {
        Err(HandoffError::EnvNameNotAVariable {
            entry: entry.to_string(),
        })
    }
}

impl Lane {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::External => "external",
        }
    }
}

impl Jail {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enforced => "enforced",
            Self::NonEnforced => "non-enforced",
        }
    }
}

impl Egress {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SidecarResolved => "sidecar-resolved",
            Self::ProviderManaged => "provider-managed",
        }
    }
}

impl fmt::Display for Lane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for Jail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for Egress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a handoff card was answered. One name carries the whole reason, so the answer a stream records is
/// the answer that was given and nothing has to be reconstructed from prose around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The operator approved the revision this card cites, and `covers` places the card inside it.
    ApprovedRevision,
    /// The operator answered no.
    Denied,
    /// A unit earlier in the plan's order was denied, so this one never reached a driver.
    Blocked,
    /// The plan no longer states the revision that was approved, or it does not validate: the batch is
    /// void and the owner is asked again.
    VoidRevision,
    /// The card reaches past its unit's scope. A narrower card is normal, a wider one re-plans.
    OutsideScope,
    /// Nothing was recorded for this card. No card dispatches in this state.
    Undecided,
    /// The card asks for an environment variable the session's driver never received.
    EnvNotGranted,
}

impl Verdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApprovedRevision => "approved_revision",
            Self::Denied => "denied",
            Self::Blocked => "blocked",
            Self::VoidRevision => "void_revision",
            Self::OutsideScope => "outside_scope",
            Self::Undecided => "undecided",
            Self::EnvNotGranted => "env_not_granted",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a handoff does not go on the wire. Each arm points at a field the owner has to fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffError {
    EmptyField(&'static str),
    EmptyPlan,
    EmptyScope,
    EmptyLease,
    AbsolutePath {
        path: String,
    },
    ParentTraversal {
        path: String,
    },
    WriteWithoutLease {
        paths: Vec<String>,
    },
    LeaseOutsideWriteScope {
        paths: Vec<String>,
    },
    LeaseOutsideReadScope {
        paths: Vec<String>,
    },
    EnvNameNotAVariable {
        entry: String,
    },
    NoCostCeiling,
    JailFlagMismatch {
        lane: &'static str,
        expected: &'static str,
        found: &'static str,
    },
    EgressFlagMismatch {
        lane: &'static str,
        expected: &'static str,
        found: &'static str,
    },
    DuplicateUnit {
        unit_id: String,
    },
    UnknownDependency {
        unit_id: String,
        depends_on: String,
    },
    DependencyCycle {
        unit_ids: Vec<String>,
    },
    RevisionNotDerived {
        stated: String,
        digest: String,
    },
    UnknownUnit {
        unit_id: String,
    },
    RevisionMismatch {
        unit_id: String,
        card_revision: String,
        plan_revision: String,
    },
    ScopeOutsidePlan {
        unit_id: String,
        paths: Vec<String>,
    },
}

impl fmt::Display for HandoffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField(field) => {
                write!(f, "`{field}` is empty: a handoff states it, not a prompt")
            }
            Self::EmptyPlan => write!(f, "the plan declares no work unit"),
            Self::EmptyScope => write!(f, "the scope names neither a write path nor a read path"),
            Self::EmptyLease => write!(f, "a single-writer lease claims no path"),
            Self::AbsolutePath { path } => {
                write!(f, "`{path}` is absolute: scope stays workspace-relative")
            }
            Self::ParentTraversal { path } => {
                write!(
                    f,
                    "`{path}` steps out of the workspace with a parent segment"
                )
            }
            Self::WriteWithoutLease { paths } => write!(
                f,
                "a read-only lease cannot cover write path(s) {}: a write needs a single-writer lease",
                paths.join(", ")
            ),
            Self::LeaseOutsideWriteScope { paths } => write!(
                f,
                "the lease claims path(s) {} that the write scope does not list",
                paths.join(", ")
            ),
            Self::LeaseOutsideReadScope { paths } => write!(
                f,
                "the lease claims path(s) {} that the read scope does not list",
                paths.join(", ")
            ),
            Self::EnvNameNotAVariable { entry } => write!(
                f,
                "`{entry}` is not an environment variable name: the allowlist carries names only"
            ),
            Self::NoCostCeiling => write!(
                f,
                "no ceiling is set: a card states at least one of seconds, tokens or credits"
            ),
            Self::JailFlagMismatch {
                lane,
                expected,
                found,
            } => write!(
                f,
                "the {lane} lane carries jail `{found}`, expected `{expected}`"
            ),
            Self::EgressFlagMismatch {
                lane,
                expected,
                found,
            } => write!(
                f,
                "the {lane} lane carries egress `{found}`, expected `{expected}`"
            ),
            Self::DuplicateUnit { unit_id } => {
                write!(f, "unit `{unit_id}` is declared twice in one plan")
            }
            Self::UnknownDependency {
                unit_id,
                depends_on,
            } => write!(
                f,
                "unit `{unit_id}` depends on `{depends_on}`, which this plan does not declare"
            ),
            Self::DependencyCycle { unit_ids } => write!(
                f,
                "units {} depend on each other in a cycle: no order runs them",
                unit_ids.join(", ")
            ),
            Self::RevisionNotDerived { stated, digest } => write!(
                f,
                "`{stated}` is not this plan's own digest: stamp the revision as {digest}"
            ),
            Self::UnknownUnit { unit_id } => {
                write!(
                    f,
                    "card cites unit `{unit_id}`, which this plan does not declare"
                )
            }
            Self::RevisionMismatch {
                unit_id,
                card_revision,
                plan_revision,
            } => write!(
                f,
                "unit `{unit_id}` is approved under {card_revision} but the plan is {plan_revision}"
            ),
            Self::ScopeOutsidePlan { unit_id, paths } => write!(
                f,
                "unit `{unit_id}` reaches path(s) {} outside the approved revision: re-plan and ask again",
                paths.join(", ")
            ),
        }
    }
}

impl std::error::Error for HandoffError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(write: &[&str], read: &[&str]) -> Scope {
        Scope {
            write: write.iter().map(|path| (*path).to_string()).collect(),
            read: read.iter().map(|path| (*path).to_string()).collect(),
        }
    }

    fn unit(unit_id: &str, depends_on: &[&str]) -> PlanUnit {
        let path = format!("docs/{unit_id}.md");
        PlanUnit {
            unit_id: unit_id.to_string(),
            objective: format!("unit {unit_id}"),
            depends_on: depends_on.iter().map(|id| (*id).to_string()).collect(),
            scope: scope(&[path.as_str()], &[]),
        }
    }

    fn sample_plan() -> TeamPlanDag {
        let mut plan = TeamPlanDag {
            plan_id: "p-1".to_string(),
            revision: String::new(),
            units: vec![
                PlanUnit {
                    unit_id: "u-1".to_string(),
                    objective: "đóng gói wire types".to_string(),
                    depends_on: vec![],
                    scope: scope(
                        &["protocol/src/handoff.rs"],
                        &["docs/SPEC.md", "protocol/src/event.rs"],
                    ),
                },
                PlanUnit {
                    unit_id: "u-2".to_string(),
                    objective: "viết tài liệu điều phối".to_string(),
                    depends_on: vec!["u-1".to_string()],
                    scope: scope(&["docs/orchestration.md"], &[]),
                },
            ],
        };
        plan.revision = plan.digest();
        plan
    }

    /// A card that satisfies every rule, so each test can break exactly one.
    fn sample_card() -> HandoffCard {
        HandoffCard {
            card_id: "c-1".to_string(),
            unit_id: "u-1".to_string(),
            plan_revision: sample_plan().revision,
            backend: "acp:opencode".to_string(),
            lane: Lane::External,
            jail: Jail::NonEnforced,
            egress: Egress::ProviderManaged,
            scope: scope(
                &["protocol/src/handoff.rs"],
                &["docs/SPEC.md", "protocol/src/event.rs"],
            ),
            lease: Lease {
                mode: LeaseMode::SingleWriter,
                paths: vec!["protocol/src/handoff.rs".to_string()],
            },
            env_allowlist: vec!["XDG_CONFIG_HOME".to_string(), "PATH".to_string()],
            cap: CostCap {
                seconds: Some(600),
                tokens: None,
                credits: None,
            },
        }
    }

    fn wire(value: &HandoffObject) -> String {
        let bytes = value.encode().expect("handoff encodes");
        String::from_utf8(bytes).expect("a frame is utf-8")
    }

    #[test]
    fn the_sample_card_is_valid_before_anything_is_broken() {
        assert_eq!(sample_card().validate(), Ok(()));
        assert_eq!(sample_plan().validate(), Ok(()));
        assert_eq!(sample_plan().covers(&sample_card()), Ok(()));
    }

    #[test]
    fn one_handoff_is_exactly_one_wire_object() {
        let json = wire(&HandoffObject::Card(sample_card()));
        assert!(
            json.starts_with(r#"{"v":1,"type":"handoff_card","#),
            "{json}"
        );
        assert!(json.ends_with("}\n"), "frame must be newline-terminated");
        assert_eq!(json.matches('\n').count(), 1, "one frame per handoff");
        assert_eq!(
            json.matches('{').count(),
            4,
            "the frame plus scope, lease and cap: {json}"
        );
        assert_eq!(
            HandoffObject::decode(&json).expect("the frame parses back"),
            HandoffObject::Card(sample_card())
        );
    }

    #[test]
    fn every_field_a_reviewer_needs_is_a_field() {
        let json = wire(&HandoffObject::Card(sample_card()));
        for key in [
            "\"card_id\":",
            "\"unit_id\":",
            "\"plan_revision\":",
            "\"backend\":",
            "\"lane\":\"external\"",
            "\"jail\":\"non-enforced\"",
            "\"egress\":\"provider-managed\"",
            "\"scope\":{\"write\":[",
            "\"lease\":{\"mode\":\"single_writer\"",
            "\"env_allowlist\":[",
            "\"cap\":{\"seconds\":600,\"tokens\":null,\"credits\":null}",
        ] {
            assert!(json.contains(key), "wire object is missing {key}: {json}");
        }
    }

    #[test]
    fn a_plan_travels_as_its_own_object() {
        let json = wire(&HandoffObject::Plan(sample_plan()));
        assert!(
            json.starts_with(r#"{"v":1,"type":"team_plan","plan_id":"p-1","#),
            "{json}"
        );
        assert_eq!(json.matches('\n').count(), 1);
        assert_eq!(
            HandoffObject::decode(&json).expect("the plan parses back"),
            HandoffObject::Plan(sample_plan())
        );
    }

    #[test]
    fn a_handoff_frame_refuses_a_schema_it_does_not_speak() {
        let stale = wire(&HandoffObject::Card(sample_card())).replace(r#""v":1,"#, r#""v":2,"#);
        assert_eq!(
            HandoffObject::decode(&stale),
            Err(DecodeError::UnsupportedSchema { line: 1, found: 2 })
        );
    }

    #[test]
    fn an_external_lane_that_forgot_its_flags_is_refused() {
        let mut card = sample_card();
        card.jail = Jail::Enforced;
        assert_eq!(
            card.validate(),
            Err(HandoffError::JailFlagMismatch {
                lane: "external",
                expected: "non-enforced",
                found: "enforced",
            })
        );

        let mut card = sample_card();
        card.egress = Egress::SidecarResolved;
        assert_eq!(
            card.validate(),
            Err(HandoffError::EgressFlagMismatch {
                lane: "external",
                expected: "provider-managed",
                found: "sidecar-resolved",
            })
        );
    }

    #[test]
    fn a_native_lane_may_not_claim_the_freedom_of_an_external_one() {
        let mut card = sample_card();
        card.lane = Lane::Native;
        assert_eq!(
            card.validate(),
            Err(HandoffError::JailFlagMismatch {
                lane: "native",
                expected: "enforced",
                found: "non-enforced",
            })
        );
        card.jail = Jail::Enforced;
        assert_eq!(
            card.validate(),
            Err(HandoffError::EgressFlagMismatch {
                lane: "native",
                expected: "sidecar-resolved",
                found: "provider-managed",
            })
        );
        card.egress = Egress::SidecarResolved;
        assert_eq!(card.validate(), Ok(()));
    }

    #[test]
    fn a_write_without_an_effective_lease_is_refused_not_warned() {
        let mut card = sample_card();
        card.lease.paths = vec![];
        assert_eq!(card.validate(), Err(HandoffError::EmptyLease));

        let mut card = sample_card();
        card.lease.mode = LeaseMode::ReadOnly;
        assert_eq!(
            card.validate(),
            Err(HandoffError::WriteWithoutLease {
                paths: vec!["protocol/src/handoff.rs".to_string()],
            })
        );
    }

    #[test]
    fn a_lease_claims_only_paths_the_card_declared() {
        let mut card = sample_card();
        card.lease.paths.push("protocol/src/lib.rs".to_string());
        assert_eq!(
            card.validate(),
            Err(HandoffError::LeaseOutsideWriteScope {
                paths: vec!["protocol/src/lib.rs".to_string()],
            })
        );

        let mut card = sample_card();
        card.scope = scope(&[], &["docs/SPEC.md"]);
        card.lease = Lease {
            mode: LeaseMode::ReadOnly,
            paths: vec!["docs/STATUS.md".to_string()],
        };
        assert_eq!(
            card.validate(),
            Err(HandoffError::LeaseOutsideReadScope {
                paths: vec!["docs/STATUS.md".to_string()],
            })
        );
    }

    #[test]
    fn the_environment_allowlist_carries_names_not_values() {
        for entry in [
            "OPENAI_API_KEY=sk-abc",
            "PATH=/usr/local/bin",
            "$XDG_CONFIG_HOME",
            "LANG fr_FR",
            "",
        ] {
            let mut card = sample_card();
            card.env_allowlist = vec![entry.to_string()];
            assert_eq!(
                card.validate(),
                Err(HandoffError::EnvNameNotAVariable {
                    entry: entry.to_string(),
                }),
                "`{entry}` crossed the bridge as an allowlist entry"
            );
        }
    }

    #[test]
    fn scope_paths_stay_inside_the_workspace() {
        for path in [
            "/etc/passwd",
            "~/secrets",
            "C:\\dev\\app",
            "../outside.rs",
            "src/../src/lib.rs",
        ] {
            let mut card = sample_card();
            card.scope.write = vec![path.to_string()];
            card.lease.paths = vec![path.to_string()];
            assert!(
                matches!(
                    card.validate(),
                    Err(HandoffError::AbsolutePath { .. })
                        | Err(HandoffError::ParentTraversal { .. })
                ),
                "`{path}` was accepted as a scope path"
            );
        }
        let mut card = sample_card();
        card.scope.read = vec!["".to_string()];
        assert_eq!(card.validate(), Err(HandoffError::EmptyField("scope path")));
    }

    #[test]
    fn a_card_that_states_no_ceiling_does_not_run_uncapped() {
        let mut card = sample_card();
        card.cap = CostCap::default();
        assert_eq!(card.validate(), Err(HandoffError::NoCostCeiling));
    }

    #[test]
    fn an_unnamed_handoff_is_refused_field_by_field() {
        for field in ["card_id", "unit_id", "plan_revision", "backend"] {
            let mut card = sample_card();
            match field {
                "card_id" => card.card_id.clear(),
                "unit_id" => card.unit_id.clear(),
                "plan_revision" => card.plan_revision.clear(),
                _ => card.backend.clear(),
            }
            assert_eq!(card.validate(), Err(HandoffError::EmptyField(field)));
        }

        let mut card = sample_card();
        card.scope = Scope::default();
        card.lease = Lease {
            mode: LeaseMode::ReadOnly,
            paths: vec![],
        };
        assert_eq!(card.validate(), Err(HandoffError::EmptyScope));
    }

    #[test]
    fn a_plan_needs_named_units_and_edges_that_exist() {
        let mut plan = sample_plan();
        plan.units[1].depends_on = vec!["u-9".to_string()];
        assert_eq!(
            plan.validate(),
            Err(HandoffError::UnknownDependency {
                unit_id: "u-2".to_string(),
                depends_on: "u-9".to_string(),
            })
        );

        let mut plan = sample_plan();
        plan.units.push(plan.units[0].clone());
        assert_eq!(
            plan.validate(),
            Err(HandoffError::DuplicateUnit {
                unit_id: "u-1".to_string(),
            })
        );

        let mut plan = sample_plan();
        plan.units[0].depends_on = vec!["u-2".to_string()];
        assert_eq!(
            plan.validate(),
            Err(HandoffError::DependencyCycle {
                unit_ids: vec!["u-1".to_string(), "u-2".to_string()],
            })
        );

        // A unit that only waits behind the cycle never gets its turn either, so it is reported with
        // the cycle: the finding is "no order runs these", not "this node is the culprit".
        let mut plan = sample_plan();
        plan.units[0].depends_on = vec!["u-1".to_string()];
        assert_eq!(
            plan.validate(),
            Err(HandoffError::DependencyCycle {
                unit_ids: vec!["u-1".to_string(), "u-2".to_string()],
            })
        );

        let mut plan = sample_plan();
        plan.units[0].depends_on = vec!["u-1".to_string()];
        plan.units[1].depends_on = vec![];
        assert_eq!(
            plan.validate(),
            Err(HandoffError::DependencyCycle {
                unit_ids: vec!["u-1".to_string()],
            })
        );

        let mut plan = sample_plan();
        plan.units = vec![];
        assert_eq!(plan.validate(), Err(HandoffError::EmptyPlan));
    }

    #[test]
    fn a_plan_that_states_a_revision_it_cannot_prove_is_refused() {
        let digest = sample_plan().revision;
        let mut plan = sample_plan();
        plan.revision = "sha256:0000".to_string();
        assert_eq!(
            plan.validate(),
            Err(HandoffError::RevisionNotDerived {
                stated: "sha256:0000".to_string(),
                digest: digest.clone(),
            }),
            "a typed revision must say what would have proved it"
        );

        // The reason the stamp is enforced: a re-worded objective is a different plan, so an approval
        // written against the old bytes cannot be read onto the new ones by anybody.
        let mut widened = sample_plan();
        widened.units[1].objective = "viết tài liệu điều phối + sửa gate".to_string();
        assert_eq!(
            widened.validate(),
            Err(HandoffError::RevisionNotDerived {
                stated: digest,
                digest: widened.digest(),
            })
        );
        assert_ne!(widened.digest(), sample_plan().revision);
    }

    #[test]
    fn the_digest_moves_with_every_field_the_owner_reads() {
        let base = sample_plan().digest();
        let mut by_plan_id = sample_plan();
        by_plan_id.plan_id = "p-2".to_string();
        let mut by_unit_id = sample_plan();
        by_unit_id.units[0].unit_id = "u-7".to_string();
        let mut by_objective = sample_plan();
        by_objective.units[0].objective = "khác".to_string();
        let mut by_edge = sample_plan();
        by_edge.units[1].depends_on = vec![];
        let mut by_scope = sample_plan();
        by_scope.units[1]
            .scope
            .read
            .push("docs/status.md".to_string());
        let mut by_write_set = sample_plan();
        by_write_set.units[1].scope.write = vec!["docs/how-it-runs.md".to_string()];
        // The digest is over the frame's bytes, and the frame lists units in the order they were written.
        let mut by_declaration = sample_plan();
        by_declaration.units.reverse();

        let digests = [
            by_plan_id.digest(),
            by_unit_id.digest(),
            by_objective.digest(),
            by_edge.digest(),
            by_scope.digest(),
            by_write_set.digest(),
            by_declaration.digest(),
        ];
        for (field, digest) in [
            "plan_id",
            "unit_id",
            "objective",
            "depends_on",
            "scope.read",
            "scope.write",
            "unit order",
        ]
        .iter()
        .zip(digests.iter())
        {
            assert_ne!(digest, &base, "{field} is missing from the digest");
        }
        assert_eq!(
            digests
                .iter()
                .collect::<std::collections::HashSet<&String>>()
                .len(),
            digests.len(),
            "two fields digested to the same revision, so one is being skipped"
        );

        let mut unstamped = sample_plan();
        unstamped.revision = "sha256:deadbeef".to_string();
        assert_eq!(unstamped.digest(), base, "the revision stamps itself");
    }

    #[test]
    fn the_units_run_in_dependency_order_not_declaration_order() {
        let mut plan = sample_plan();
        plan.units.reverse();
        assert_eq!(
            plan.order(),
            Ok(vec!["u-1".to_string(), "u-2".to_string()]),
            "a unit written before the one it waits for still runs second"
        );
    }

    #[test]
    fn a_chain_and_its_ties_settle_one_wave_at_a_time() {
        let mut plan = sample_plan();
        plan.units = vec![
            unit("d", &[]),
            unit("c", &["b"]),
            unit("b", &["a"]),
            unit("a", &[]),
        ];
        assert_eq!(
            plan.order(),
            Ok(vec![
                "a".to_string(),
                "d".to_string(),
                "b".to_string(),
                "c".to_string()
            ]),
            "the first wave is ordered by unit_id, and nothing runs before its own wave"
        );
    }

    #[test]
    fn a_cycle_names_every_unit_no_order_can_run() {
        let mut plan = sample_plan();
        plan.units[0].depends_on = vec!["u-2".to_string()];
        assert_eq!(
            plan.order(),
            Err(HandoffError::DependencyCycle {
                unit_ids: vec!["u-1".to_string(), "u-2".to_string()],
            })
        );
    }

    #[test]
    fn coverage_is_the_revision_the_owner_approved() {
        let mut card = sample_card();
        card.unit_id = "u-7".to_string();
        assert_eq!(
            sample_plan().covers(&card),
            Err(HandoffError::UnknownUnit {
                unit_id: "u-7".to_string(),
            })
        );

        let mut card = sample_card();
        card.plan_revision = "sha256:0000".to_string();
        assert_eq!(
            sample_plan().covers(&card),
            Err(HandoffError::RevisionMismatch {
                unit_id: "u-1".to_string(),
                card_revision: "sha256:0000".to_string(),
                plan_revision: sample_plan().revision,
            })
        );

        let mut card = sample_card();
        card.scope.read.push("xtask/src/laws.rs".to_string());
        assert_eq!(
            sample_plan().covers(&card),
            Err(HandoffError::ScopeOutsidePlan {
                unit_id: "u-1".to_string(),
                paths: vec!["xtask/src/laws.rs".to_string()],
            })
        );
    }

    #[test]
    fn a_narrower_card_than_its_unit_is_the_normal_case() {
        let mut card = sample_card();
        card.scope = scope(&["protocol/src/handoff.rs"], &[]);
        assert_eq!(card.validate(), Ok(()));
        assert_eq!(sample_plan().covers(&card), Ok(()));
    }

    #[test]
    fn the_display_spelling_is_the_wire_spelling() {
        let lanes = [Lane::Native, Lane::External];
        let jails = [Jail::Enforced, Jail::NonEnforced];
        let egresses = [Egress::SidecarResolved, Egress::ProviderManaged];
        for lane in lanes {
            assert_eq!(
                serde_json::to_string(&lane).expect("lane serializes"),
                format!("\"{lane}\""),
                "a consumer prints a lane the wire does not carry"
            );
        }
        for jail in jails {
            assert_eq!(
                serde_json::to_string(&jail).expect("jail serializes"),
                format!("\"{jail}\""),
                "a consumer prints a jail flag the wire does not carry"
            );
        }
        for egress in egresses {
            assert_eq!(
                serde_json::to_string(&egress).expect("egress serializes"),
                format!("\"{egress}\""),
                "a consumer prints an egress flag the wire does not carry"
            );
        }
        assert_eq!(
            jails[1].to_string(),
            "non-enforced",
            "the external lane flag drifted from the wording a card must carry"
        );
        assert_eq!(
            egresses[1].to_string(),
            "provider-managed",
            "the external lane flag drifted from the wording a card must carry"
        );
        let verdicts = [
            (Verdict::ApprovedRevision, "approved_revision"),
            (Verdict::Denied, "denied"),
            (Verdict::Blocked, "blocked"),
            (Verdict::VoidRevision, "void_revision"),
            (Verdict::OutsideScope, "outside_scope"),
            (Verdict::Undecided, "undecided"),
            (Verdict::EnvNotGranted, "env_not_granted"),
        ];
        for (verdict, spelling) in verdicts {
            assert_eq!(
                serde_json::to_string(&verdict).expect("verdict serializes"),
                format!("\"{spelling}\""),
                "a consumer prints a verdict the wire does not carry"
            );
            assert_eq!(verdict.to_string(), spelling);
        }
        assert!(
            serde_json::from_str::<Verdict>("\"asked_later\"").is_err(),
            "an unrecorded verdict must be refused, not defaulted to"
        );
    }

    #[test]
    fn a_rejection_says_which_field_to_fix() {
        let mut card = sample_card();
        card.backend.clear();
        assert_eq!(
            card.validate().unwrap_err().to_string(),
            "`backend` is empty: a handoff states it, not a prompt"
        );

        let mut plan = sample_plan();
        plan.units[1].depends_on = vec!["u-1".to_string(), "u-1".to_string()];
        plan.revision = plan.digest();
        assert_eq!(plan.validate(), Ok(()));
    }
}
