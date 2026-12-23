use serde_json::Value;

use crate::acp::admission::FirstPromptCheck;

pub(super) const CHECK: FirstPromptCheck = FirstPromptCheck {
    method: "_account/read",
    decide,
};

fn decide(reply: Option<&Value>) -> Result<(), String> {
    let kind = reply
        .and_then(|reply| reply.pointer("/plan/kind"))
        .and_then(Value::as_str);
    if kind == Some("api") {
        return Err(
            "Mistral Vibe is using API access, not a Mistral plan. Nexus runs Vibe on a Mistral plan only. \
            Run `vibe --setup` in a terminal and sign in in your browser with an account that has a plan. \
            Then send again."
                .into(),
        );
    }
    Ok(())
}
