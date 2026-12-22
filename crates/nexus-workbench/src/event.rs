//! What the webview sees: the twin of this crate's `contract.ts`. The data lives in `nexus-session-types`, which
//! builds for the browser too. This module keeps it at its old path and adds what reads this computer.

pub use nexus_session_types::event::*;

/// What a session agent knows only on a computer that runs it.
pub trait SessionAgentExt {
    /// A policy id (`openai/gpt-6.1-terra`) as the agent names the model (`gpt-6.1-terra`): a coding agent's
    /// `LocalAgentT::provider_model_id`, which the host applies at launch, and the id itself for Nexus's own agent. A
    /// ChatGPT plan rejects the prefixed id.
    fn native_model(self, id: &str) -> String;
}

impl SessionAgentExt for SessionAgent {
    fn native_model(self, id: &str) -> String {
        crate::harness::harness(self).native_model(id)
    }
}
