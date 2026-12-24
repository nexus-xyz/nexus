//! When an approval's one shown line is the whole action. The card, a closed request's row and a notification read the
//! same rule. The phone's copy is `apps/mobile/src/approval-preview.ts`; `fixtures/approval_preview.json` holds both.

use serde_json::Value;

use crate::event::SessionAgent;
use crate::hidden_chars::has_hidden;
use crate::tool_rows::{COMMAND_KEYS, FOLDER_KEYS, RequestFolder, request_folder};

/// The command of a shell request, when no field beside it changes what runs. Its folder is not part of it.
pub fn compact_command<'a>(agent: Option<SessionAgent>, tool: &str, input: &'a Value) -> Option<&'a str> {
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

/// Text suitable for quick approval when the surface shows it whole and shows any reported folder. None with a hidden
/// character: that request is read in its card.
pub fn complete_action<'a>(
    agent: Option<SessionAgent>,
    tool: &str,
    input: &'a Value,
    shown_folder: Option<&str>,
) -> Option<&'a str> {
    let action = match tool {
        "Bash" | "exec_command" => {
            match request_folder(input) {
                RequestFolder::Absent => {}
                RequestFolder::Reported(folder) if Some(folder) == shown_folder => {}
                RequestFolder::Reported(_) | RequestFolder::Uncertain => return None,
            }
            compact_command(agent, tool, input).or_else(|| input.as_str())?
        }
        "WebFetch" if input.as_object().is_some_and(|fields| fields.len() == 1) => input["url"].as_str()?,
        _ => return None,
    };
    (!has_hidden(action) && !shown_folder.is_some_and(has_hidden)).then_some(action)
}
