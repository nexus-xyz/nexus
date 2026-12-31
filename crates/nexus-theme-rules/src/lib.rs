//! The colour theme and layout rules every Nexus app follows, in one place so each app refuses and accepts the same
//! themes.
//!
//! The server's rules are the source of truth: each app accepts and refuses exactly what the server does.
//!
//! - [`colour`]: the colour syntaxes, compositing and WCAG contrast, the form the server stores.
//! - [`tokens`]: the two token sets, the account's ([`tokens::ACCOUNT`]) and a catalog manifest's
//!   ([`tokens::CATALOG`]), with their contrast pairs, Nexus's own values and how each measures contrast.
//! - [`theme`]: a catalog manifest (`{ light?, dark?, layout?, background? }`) checked as a whole.
//! - [`account_theme`]: a theme as the account keeps it, with its version, name and description, every refusal named.
//! - [`layout`]: how a theme may arrange the desktop workspace.
//! - [`background`]: a theme's pixel-scene background: two images by content hash and bounded numbers.
//! - [`account`]: the account's choice (`{ selected, imported }`) and the theme it puts on.
//! - [`builtin`]: the themes that ship with Nexus.
//! - [`page_notice`]: when a theme's web page may open, and when the person must agree first.
//!
//! Every refusal is a [`Refusal`] with a stable code, so callers and the shared fixtures can compare them.

pub mod account;
pub mod account_theme;
pub mod background;
pub mod builtin;
pub mod colour;
pub mod layout;
pub mod page_notice;
mod refusal;
pub mod theme;
pub mod tokens;

pub use background::Background;
pub use colour::Rgba;
pub use layout::Layout;
pub use refusal::Refusal;
pub use theme::{Colours, Theme};
