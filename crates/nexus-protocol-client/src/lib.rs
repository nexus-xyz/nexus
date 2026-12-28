//! The core protocol's client (`docs/protocol`): one connection to one server, for the engine or for Gateway.
//!
//! [`Client::new`] gives a handle and a [`Driver`]. The app runs the driver as one task. The handle makes calls and
//! subscriptions from anywhere, and the driver keeps the connection:
//!
//! - it reconnects after a drop, with a wait that doubles, and does what the close code asks for;
//! - after a reconnect it watches each subscription again, a session from its last `seq`;
//! - it sends a call again only when that is safe: a read, or a change with an `idempotencyKey`;
//! - it calls `ping` when the server goes quiet, and reconnects when nothing answers;
//! - it puts a new token on a Gateway connection before the old one ends.
//!
//! The crate has no runtime of its own. A [`Transport`] opens sockets and a [`Runtime`] sleeps:
//!
//! | Where | Transport | Runtime |
//! | --- | --- | --- |
//! | Native | [`transport::TokioTransport`], or `UnixTransport` for the engine on this computer | [`TokioRuntime`] |
//! | Browser | [`transport::BrowserTransport`] | the app's executor (GPUI's, in `nexus-desktop-protocol`) |
//! | Tests | [`transport::pair`] | the test's own clock |

mod client;
mod config;
mod connection;
mod driver;
mod hello;
mod marker;
mod reconnect;
mod runtime;
mod shared;
pub mod transport;
mod watch;

pub use client::{CallError, Client};
pub use config::{Config, Timings, Tokens};
pub use driver::Driver;
pub use marker::{BoxFuture, MaybeSend};
pub use runtime::Runtime;
#[cfg(not(target_family = "wasm"))]
pub use runtime::TokioRuntime;
pub use shared::Status;
pub use transport::Transport;
pub use watch::{Watch, WatchItem};
