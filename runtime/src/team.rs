//! The orchestrator seam: what a handoff was decided as, before any driver is asked to run it.
//!
//! [`approve::Ledger`] is the only place a plan-level approval is interpreted, so T013's lease gate, T030's
//! waves and T035's card view all read the same answer instead of each re-deciding what a nod meant.

pub mod approve;

pub use approve::Ledger;
