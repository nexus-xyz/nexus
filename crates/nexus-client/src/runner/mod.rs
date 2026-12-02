//! The machine runner of "bring your own cloud". A company runs `nexus runner <dispatch-script>` in its own cloud
//! account. The runner dials Gateway and waits. For each job Gateway sends (start, sleep or delete a machine), the
//! runner runs the script once, with the job's inputs as environment variables, and reports how it went.
//!
//! - [`protocol`]: the JSON messages, the contract version, and the limits both sides agree on. Always built; it
//!   needs only serde, so Gateway can depend on it.
//! - [`env`]: the environment a job's script gets, and how long it may run.
//! - [`output`]: the script's output: the secret scrub, the 64 KB tail and the `nexus-result` line.
//! - `dial`, `exec` and `connection` (feature `runner`, Unix): the script's process, and the WebSocket.

pub mod env;
pub mod output;
pub mod protocol;

#[cfg(all(feature = "runner", unix))]
mod connection;
#[cfg(all(feature = "runner", unix))]
mod dial;
#[cfg(all(feature = "runner", unix))]
mod exec;

#[cfg(all(feature = "runner", unix))]
pub use connection::{Config, Error, Event, Waits, run};
#[cfg(all(feature = "runner", unix))]
pub use exec::{Finished, Limits, run_job};
