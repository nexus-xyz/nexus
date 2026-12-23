//! Exact input and concise previews for command approvals.

use nexus_session_types::event::{ApprovalReview, SessionAgent};
use nexus_session_types::tool_rows::{COMMAND_KEYS, FOLDER_KEYS, RequestFolder, request_folder};
pub use nexus_view_models::tool_words::target as summarize;
use nexus_view_models::tool_words::target_line;
use serde_json::Value;

/// Exact command text, including compound and multiline commands. Generic tools retain their full input.
pub fn payload(agent: Option<SessionAgent>, tool: &str, input: &Value) -> String {
    payload_for_review(agent, tool, input, ApprovalReview::Standard)
}

pub(crate) fn payload_for_review(
    agent: Option<SessionAgent>,
    tool: &str,
    input: &Value,
    review: ApprovalReview,
) -> String {
    if review == ApprovalReview::Standard
        && let Some(command) = compact_command(agent, tool, input)
    {
        return command.to_string();
    }
    if let Some(text) = input.as_str() {
        return text.to_owned();
    }
    serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
}

fn compact_command<'a>(agent: Option<SessionAgent>, tool: &str, input: &'a Value) -> Option<&'a str> {
    if !matches!(tool, "Bash" | "exec_command") {
        return None;
    }
    let claude_shell = agent == Some(SessionAgent::Claude) && tool == "Bash";
    let codex_shell = agent == Some(SessionAgent::Codex);
    let mut folders = FOLDER_KEYS.iter().filter_map(|key| input.get(*key));
    match (folders.next(), folders.next(), folders.next()) {
        (None, None, None) => {}
        (Some(folder), None, None) if folder.is_string() => {}
        (Some(first), Some(second), None) if first.is_string() && first == second => {}
        _ => return None,
    }
    let mut fields = input.as_object()?.iter().filter(|(key, value)| {
        !(FOLDER_KEYS.contains(&key.as_str())
            || matches!(key.as_str(), "description" | "timeout")
            || (claude_shell && key.as_str() == "run_in_background")
            || (codex_shell
                && (matches!(
                    key.as_str(),
                    "timeout_ms" | "yield_time_ms" | "max_output_tokens" | "justification"
                ) || (key.as_str() == "environmentId" && value.as_str() == Some("local")))))
    });
    let (key, value) = fields.next()?;
    if fields.next().is_some() || !COMMAND_KEYS.contains(&key.as_str()) {
        return None;
    }
    value.as_str()
}

pub fn directory(input: &Value) -> Option<&str> {
    match request_folder(input) {
        RequestFolder::Reported(folder) => Some(folder),
        RequestFolder::Absent | RequestFolder::Uncertain => None,
    }
}

/// The request preview comes from the input offered for approval.
pub fn input_summary(agent: Option<SessionAgent>, tool: &str, input: &Value) -> String {
    if !matches!(tool, "Bash" | "exec_command") {
        return summarize(input);
    }
    if let Some(command) = compact_command(agent, tool, input).or_else(|| input.as_str())
        && let Some(line) = command.lines().find(|line| !line.trim().is_empty())
    {
        return target_line(line);
    }
    if input.is_null() || input.as_object().is_some_and(serde_json::Map::is_empty) {
        String::new()
    } else {
        input.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_full_review_does_not_compact_shell_input() {
        let input = json!({"command":"make","cwd":"/work","description":"Build it","timeout":50});
        assert_eq!(payload(None, "Bash", &input), "make");
        let full = payload_for_review(None, "Bash", &input, ApprovalReview::Full);
        assert_eq!(serde_json::from_str::<Value>(&full).expect("complete input"), input);
    }

    #[test]
    fn command_previews_use_the_first_non_empty_line() {
        for command in ["make check\nprintf fixture", "\n  \nmake check\nprintf fixture"] {
            assert_eq!(input_summary(None, "Bash", &json!({"command":command})), "make check");
        }
    }
}
