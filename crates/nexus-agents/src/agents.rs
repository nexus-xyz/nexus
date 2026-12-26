//! One file per agent: its type, its entry and its [`crate::AgentT`].

mod antigravity;
mod claude;
mod codex;
mod copilot;
mod grok;
mod muse;
mod opencode;
mod vibe;

pub use antigravity::Antigravity;
pub use claude::Claude;
pub use codex::Codex;
pub use copilot::Copilot;
pub use grok::Grok;
pub use muse::Muse;
pub use opencode::Opencode;
pub use vibe::Vibe;
