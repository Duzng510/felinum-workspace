//! The sidecar: it drives an external agent over ACP and turns what that agent reports into the event
//! stream the consumer reads.
//!
//! The layering is the point of the crate. [`acp`] knows the agent's protocol and the caller knows the event
//! contract: what crosses the wire is still only a `Frame<Event>`, and the child is still born through
//! `supervisor`.
//!
//! Linux only, by repository law, and no `unsafe` here: every OS primitive this layer needs already lives
//! behind the two crates below it.

#![forbid(unsafe_code)]

/// Where one frame of a turn goes while it is being read: the REPL writes it to a terminal, the serve loop
/// frames it for a parent process, and a test collects it.
pub type Emit<'a> = &'a mut dyn FnMut(&protocol::Event);

pub mod acp;
pub mod backend;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod repl;
pub mod serve;
pub mod team;
pub mod turn;
