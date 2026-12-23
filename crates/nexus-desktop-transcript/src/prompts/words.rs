//! The approval card's words: its answers, the line saying where the session runs, which blocks are tool requests, a
//! request's exact payload and folder, and the tray's title.

use serde_json::Value;

use crate::agent_questions::{PLAN_TOOL, QUESTION_TOOL};
use crate::code_blocks::Block;
use crate::tool_rows::ask_verb;

/// The card's answers, with the canon's words (`canon_transcript.py`, `parts/approval-card.html`).
pub const ALLOW: &str = "Allow";
pub const ALLOW_SESSION: &str = "Allow for this session";
pub const DENY: &str = "Deny";
/// The rules menu, behind its own quiet link: the canon's proposed "Allow always for a pattern" (TR-X1).
pub const ALLOW_ALWAYS: &str = "Allow always…";
/// Opens the reason sent with Deny.
pub const DENY_WITH_REASON: &str = "Deny with a reason…";

/// Where the session runs, for the card's location line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunsOn {
    Here,
    Cloud,
    /// A server reached over SSH, by its saved name.
    Server(String),
}

/// The card's location line: "On this computer", "On a cloud machine", or the server's name.
pub fn place_line(place: &RunsOn) -> String {
    match place {
        RunsOn::Here => "On this computer".into(),
        RunsOn::Cloud => "On a cloud machine".into(),
        RunsOn::Server(name) => format!("On {name}"),
    }
}

/// The card's title: "Claude Code wants to run a command".
pub fn ask_title(agent: &str, tool: &str) -> String {
    format!("{agent} wants to {}", ask_verb(tool))
}

pub fn tool_request(block: &Block) -> Option<&str> {
    match block {
        Block::Approval {
            request_id,
            tool,
            answer: None,
            ..
        } if tool != QUESTION_TOOL && tool != PLAN_TOOL => Some(request_id),
        _ => None,
    }
}

/// Exact command text, including compound and multiline commands. Generic tools retain their full input.
pub fn payload(input: &Value) -> String {
    for key in ["command", "cmd"] {
        if let Some(command) = input.get(key).and_then(Value::as_str) {
            return command.to_string();
        }
    }
    // Codex's `exec_command` is its command alone.
    if let Some(command) = input.as_str() {
        return command.to_string();
    }
    serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
}

pub fn directory(input: &Value) -> Option<&str> {
    ["cwd", "workdir", "working_directory"]
        .into_iter()
        .find_map(|key| input.get(key).and_then(Value::as_str))
}

/// The tray's title: "1 command needs permission", "3 requests need permission".
pub fn needs_label(pending: &[&Block]) -> String {
    let count = pending.len();
    let commands = pending.iter().all(|block| {
        matches!(block,
        Block::Approval { input, .. } if input.get("command").is_some() || input.get("cmd").is_some())
    });
    match (commands, count) {
        (true, 1) => "1 command needs permission".into(),
        (true, _) => format!("{count} commands need permission"),
        (false, 1) => "1 request needs permission".into(),
        (false, _) => format!("{count} requests need permission"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_card_says_who_asks_what_and_where() {
        assert_eq!(ask_title("Claude Code", "Bash"), "Claude Code wants to run a command");
        assert_eq!(ask_title("Codex", "Edit"), "Codex wants to edit a file");
        assert_eq!(place_line(&RunsOn::Here), "On this computer");
        assert_eq!(place_line(&RunsOn::Cloud), "On a cloud machine");
        assert_eq!(place_line(&RunsOn::Server("build-box".into())), "On build-box");
        assert_eq!(
            (ALLOW, ALLOW_SESSION, DENY),
            ("Allow", "Allow for this session", "Deny")
        );
    }

    #[test]
    fn compound_commands_keep_their_full_payload_and_directory() {
        let input = json!({"command":"echo first && echo second\nprintf third","workdir":"/work/other"});
        assert_eq!(payload(&input), "echo first && echo second\nprintf third");
        assert_eq!(directory(&input), Some("/work/other"));
        assert_eq!(
            payload(&json!({"new_string":"entire text"})),
            "{\n  \"new_string\": \"entire text\"\n}"
        );
    }
}
