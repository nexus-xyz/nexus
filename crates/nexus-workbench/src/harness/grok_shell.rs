//! Denies Grok's native shell through the ACP client hook.

use serde_json::{Value, json};

use crate::acp::ShellHook;
use crate::orchestra::SERVER;

const HOOK: &str = "nexus-shared-terminal";
const RUN: &str = "_x.ai/hooks/run";
const TOOLS: &[&str] = &["run_terminal_cmd", "run_terminal_command", "Bash"];

pub(super) const SHELL_HOOK: ShellHook = ShellHook {
    advertised,
    names: TOOLS,
    register,
    deny,
};

fn advertised(result: &Value) -> bool {
    let hooks = &result["agentCapabilities"]["_meta"]["x.ai/hooks"];
    let offers = |key: &str, value: &str| {
        hooks[key]
            .as_array()
            .is_some_and(|values| values.iter().any(|item| item == value))
    };
    offers("blockingEvents", "pre_tool_use") && offers("decisions", "deny")
}

fn register(meta: &mut Value) {
    let matcher = format!("^({})$", TOOLS.join("|"));
    meta["x.ai/hooks"]["PreToolUse"] = json!([{ "matcher": matcher, "hookCallbackIds": [HOOK] }]);
}

fn deny(method: &str, params: &Value) -> Option<Value> {
    (method == RUN
        && params["hookCallbackId"] == HOOK
        && params["hookEventName"] == "pre_tool_use"
        && params["toolName"].as_str().is_some_and(|tool| TOOLS.contains(&tool)))
    .then(|| json!({"decision": "deny", "reason": format!("Run commands through {SERVER}__terminal_run.")}))
}
