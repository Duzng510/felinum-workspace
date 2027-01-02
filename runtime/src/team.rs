//! The orchestrator seam: what a handoff was decided as, before any driver is asked to run it.
//!
//! [`approve::Ledger`] is the only place a plan-level approval is interpreted, so T013's lease gate, T030's
//! waves and T033's card view all read the same answer instead of each re-deciding what a nod meant.
//! [`plan::read_plan`] is the one way a plan reaches that ledger: the frames law #13 reads, off a file.

pub mod approve;
pub mod plan;

pub use approve::{Ledger, in_plan_order};
pub use plan::read_plan;
