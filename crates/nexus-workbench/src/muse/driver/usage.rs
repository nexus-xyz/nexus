//! Muse Code's token reports: `session/tokenUsage` for each model call, `session/contextUsage` for the context.
//! Muse prices nothing Nexus can show as a call cost, so these carry tokens only.

use serde_json::Value;

use super::{Out, string};
use crate::event::Usage;

/// One model call. `promptTokens` counts the prompt once, cache reads and writes included; Nexus counts input
/// without them.
pub(super) fn call(params: &Value) -> Option<Out> {
    let count = |value: &Value, key: &str| value[key].as_u64();
    let raw = &params["usage"];
    let prompt = count(params, "promptTokens")?;
    let cache_read_tokens = count(raw, "cacheReadTokens").unwrap_or(0);
    let cache_write_tokens = count(raw, "cacheWriteTokens").unwrap_or(0);
    Some(Out::Call {
        model: string(params, "modelId").unwrap_or("unknown").into(),
        usage: Usage {
            input_tokens: prompt.saturating_sub(cache_read_tokens + cache_write_tokens),
            output_tokens: count(raw, "outputTokens")?,
            cache_read_tokens,
            cache_write_tokens,
            cache_writes: None,
        },
        parent: None,
    })
}

/// The context in use, and the window when Muse knows it.
pub(super) fn context(params: &Value) -> Option<Out> {
    Some(Out::ContextUsage {
        used: Some(params["usedTokens"].as_u64()?),
        size: params["windowTokens"].as_u64(),
    })
}
