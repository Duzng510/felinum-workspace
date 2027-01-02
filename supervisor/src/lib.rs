//! The sidecar's hold on the machine: what a child is born with, how it is stopped, and who else is
//! allowed to be doing the same thing.
//!
//! Three rules, one per module. A child gets an environment assembled from a list of *names* and nothing
//! else, so a handoff card can say what a tool needs without any wire carrying a value. A child leads a
//! process group of its own and is stopped through it, rung by rung. And one workspace has one sidecar,
//! because two of them editing the same tree race each other's writes and neither can tell.
//!
//! OS primitives live in `platform`, and the laws live above it: this crate is Linux-only by repository
//! law, so nothing here carries a `#[cfg]` standing in for a platform that is not supported.

pub mod child;
pub mod env;
pub mod locks;
pub mod platform;

pub use child::{Running, Stopped, start};
pub use env::{EnvPlan, HOST_PREFIX};
pub use locks::{Lock, LockError, instance, workspace};
