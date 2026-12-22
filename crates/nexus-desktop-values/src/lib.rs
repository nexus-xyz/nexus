//! Plain values shared by `nexus-desktop-core` (which reads and saves them) and `nexus-desktop-ui` (which draws with
//! them). No I/O, so the UI crate builds for WebAssembly too.

pub mod chat_width;
pub mod panel_motion;
mod title_bar;

pub use title_bar::DoubleClick;
