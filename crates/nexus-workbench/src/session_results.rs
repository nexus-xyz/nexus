//! Reading a batch of results back, at its old path (`nexus-session-types`), and the snapshot of a stored answer
//! ([`snapshot`]). `session_results/tests.rs` reads back what [`crate::linked::results`] writes.

pub use nexus_session_types::session_results::*;

pub mod snapshot;

#[cfg(test)]
mod tests;
