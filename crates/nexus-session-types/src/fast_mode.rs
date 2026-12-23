//! Which sessions can run in fast mode: a faster answer at a higher price.

use crate::event::{SessionAgent, Via};

/// Whether a session of `agent` paid `via` may run in fast mode: Claude Code always; Codex only on the person's plan,
/// because Gateway has no price for its `priority` service tier yet.
pub fn fast_allowed(agent: SessionAgent, via: Via) -> bool {
    match agent {
        SessionAgent::Claude => true,
        SessionAgent::Codex => via == Via::Subscription,
        _ => false,
    }
}

/// Whether `model` has fast mode: the models that have a fast speed. Others
/// do not take `speed: "fast"`. Either spelling: `anthropic/claude-opus-5.5` (Gateway) or `claude-opus-5-5`
/// (Claude Code).
pub fn supports_fast(model: &str) -> bool {
    // Later: a copy of the list of fast models; read it from Gateway's model list once that reports fast mode.
    let key = model.rsplit('/').next().unwrap_or(model).replace('.', "-");
    ["claude-opus-5-5", "claude-fable-5-2", "claude-opus-5"].contains(&key.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_mode_is_on_the_models_gateway_prices_it_for() {
        for model in [
            "anthropic/claude-opus-5.5",
            "claude-opus-5-5",
            "anthropic/claude-fable-5.2",
            "claude-opus-5",
        ] {
            assert!(supports_fast(model), "{model}");
        }
        for model in [
            "anthropic/claude-sonnet-5.5",
            "claude-haiku-5-5",
            "claude-opus-4-8",
            "claude-opus-5-55",
            "",
        ] {
            assert!(!supports_fast(model), "{model}");
        }
    }
}
