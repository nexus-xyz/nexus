//! The Nexus API's portable client core: what every client of Nexus Gateway shares, whatever sends its requests.
//! Nexus Desktop and the `nexus` CLI use it through `nexus-client` (reqwest on tokio); the browser app (`apps/web`)
//! uses it directly, over the browser's `fetch`. It builds for every target, `wasm32-unknown-unknown` included.
//!
//! - [`url`]: paths and query strings encoded as the browser encodes them.
//! - [`account`]: who is signed in, and in which organization.
//! - [`agent_sessions`]: the paths that steer an agent session a conversation started.
//! - [`chat`]: Gateway's chat routes, each path named once, and the typed calls every client makes on them.
//! - [`library`]: the paths of the artifacts people share and the pages they make.
//! - [`usage`]: the read-only organization Usage month, checked against the signed-in tenant.
//! - [`org`]: the organization's settings, and whether its chats may search the web.
//! - [`search`]: search over everything a person can see.
//! - [`skills`]: the skills a chat can use, and the `/` that names one.
//! - [`sse`]: the server-sent events decoder and the chat stream's outcome.
//! - [`error`]: how a call fails ([`Error`]): Gateway's error ([`CoreError`]) or no answer ([`Transport`]).
//! - [`http`]: the transport, as a trait ([`Http`]), and the JSON call every typed call is built on ([`http::call`]).

pub mod account;
pub mod agent_sessions;
pub mod chat;
pub mod error;
pub mod http;
pub mod library;
pub mod notifications;
pub mod org;
pub mod search;
pub mod skills;
pub mod sse;
pub mod url;
pub mod usage;

/// Nexus's own Gateway.
pub const DEFAULT_GATEWAY: &str = "https://api.nexus.inc";

pub use error::{CoreError, Error, Result, Transport};
pub use http::{Exchange, Http, Method, Streamed};
pub use sse::ChatOutcome;
