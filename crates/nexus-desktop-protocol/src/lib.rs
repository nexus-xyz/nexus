//! The core protocol (`docs/protocol`) in GPUI.
//!
//! [`connect`] opens one server's connection and keeps it: on tokio natively, on GPUI's own executor in a browser,
//! where there is no tokio. The [`Client`](nexus_protocol_client::Client) it gives is a handle that any view can
//! clone.
//!
//! [`SessionFeed`], [`SessionsFeed`] and [`AccountFeed`] are entities that hold what a subscription tells. A view
//! observes the entity and reads it when it draws.
//!
//! What every app that sends does alike is here too: [`change`] makes a change once, and [`words`] says a refusal in
//! plain words.

mod account;
mod change;
mod connect;
mod runtime;
mod session;
mod sessions;
pub mod words;

pub use account::AccountFeed;
pub use change::change;
#[cfg(target_family = "wasm")]
pub use connect::connect_over;
pub use connect::{connect, is_unsupported};
pub use runtime::GpuiRuntime;
pub use session::SessionFeed;
pub use sessions::SessionsFeed;
