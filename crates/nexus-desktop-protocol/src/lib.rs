//! The core protocol (`docs/protocol`) in GPUI.
//!
//! [`connect`] opens one server's connection and keeps it: on tokio natively, on GPUI's own executor in a browser,
//! where there is no tokio. The [`Client`](nexus_protocol_client::Client) it gives is a handle that any view can
//! clone.
//!
//! [`SessionFeed`], [`SessionsFeed`] and [`AccountFeed`] are entities that hold what a subscription tells. A view
//! observes the entity and reads it when it draws.

mod account;
mod connect;
mod runtime;
mod session;
mod sessions;

pub use account::AccountFeed;
pub use connect::connect;
pub use runtime::GpuiRuntime;
pub use session::SessionFeed;
pub use sessions::SessionsFeed;
