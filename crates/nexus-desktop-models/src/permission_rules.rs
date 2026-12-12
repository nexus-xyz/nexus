//! The approval card's rules: its answers' words, the line saying where the session runs, the rule "Allow for this
//! session" keeps, which blocks are tool requests, a request's exact payload and folder, and the tray's title. The
//! app's `workspace/permission_queue.rs` draws the card and keeps the queue.

use nexus_workbench::event::{PLAN_TOOL, PermissionSuggestion, QUESTION_TOOL};
use serde_json::Value;

use crate::code_blocks::Block;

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

/// The rule "Allow for this session" keeps, as the phone's answer picks it (`session_sync/control/answer.rs`'s
/// `session_rule`): Codex's and Nexus's `acceptForSession`, else a rule the agent already scoped to the session. A rule
/// saved past the session never stands in for it, so with none the button does not show.
pub fn session_suggestion(suggestions: &[PermissionSuggestion]) -> Option<usize> {
    let raw = |ix: usize| &suggestions[ix].raw;
    (0..suggestions.len())
        .find(|&ix| raw(ix).as_str() == Some("acceptForSession"))
        .or_else(|| {
            (0..suggestions.len()).find(|&ix| {
                let raw = raw(ix);
                let field = |key: &str| raw.get(key).and_then(Value::as_str);
                field("destination") == Some("session")
                    && field("behavior") != Some("deny")
                    && match field("type") {
                        Some("setMode") => field("mode") == Some("acceptEdits"),
                        Some("addRules" | "addDirectories") => true,
                        _ => false,
                    }
            })
        })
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
pub fn payload(tool: &str, input: &Value) -> String {
    for key in ["command", "cmd"] {
        if let Some(command) = input.get(key).and_then(Value::as_str) {
            return command.to_string();
        }
    }
    if tool == "exec_command"
        && let Some(command) = input.as_str()
    {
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
    fn allow_for_this_session_keeps_only_a_rule_scoped_to_the_session() {
        let suggestion = |raw: Value| PermissionSuggestion {
            kind: String::new(),
            label: String::new(),
            raw,
        };
        let project = suggestion(
            json!({"type":"addRules","destination":"localSettings","behavior":"allow",
            "rules":[{"toolName":"Bash","ruleContent":"npm test:*"}]}),
        );
        let edits = suggestion(json!({"type":"setMode","mode":"acceptEdits","destination":"session"}));
        let deny = suggestion(json!({"type":"addRules","destination":"session","behavior":"deny"}));
        // A rule saved past the session never stands in: no button.
        assert_eq!(session_suggestion(std::slice::from_ref(&project)), None);
        assert_eq!(session_suggestion(&[project.clone(), deny.clone(), edits]), Some(2));
        assert_eq!(
            session_suggestion(&[deny, project, suggestion(json!("acceptForSession"))]),
            Some(2)
        );
    }

    #[test]
    fn compound_commands_keep_their_full_payload_and_directory() {
        let input = json!({"command":"echo first && echo second\nprintf third","workdir":"/work/other"});
        assert_eq!(payload("Bash", &input), "echo first && echo second\nprintf third");
        assert_eq!(directory(&input), Some("/work/other"));
        assert_eq!(
            payload("Edit", &json!({"new_string":"entire text"})),
            "{\n  \"new_string\": \"entire text\"\n}"
        );
    }
}
