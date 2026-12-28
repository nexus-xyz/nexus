//! The buttons on a session's notification ([`crate::notify`]): "Allow once" for a command the body shows whole,
//! "Answer" for a question, "Review" for a plan, and "Open" otherwise. A turn's end has none: a click opens it.

use nexus_workbench::approval_preview::complete_action;
use nexus_workbench::event::WbEvent;
use nexus_workbench::tool_rows::shows_whole_line;
use serde_json::Value;

use crate::notify_text::{ASK_CHARS, cut};

/// The button that allows the approval once, from the notification.
pub const ALLOW: &str = "allow";
/// The button that opens the session, as a click on the notification does.
pub const OPEN: &str = "open";

/// What a notification offers: its buttons, as (id, label), and the request "Allow once" answers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Buttons {
    pub shown: Vec<(&'static str, &'static str)>,
    pub allows: Option<String>,
}

/// The buttons for `event`'s notification. "Allow once" comes only with a command or an address that the body shows
/// whole, on one line and uncut, so the person allows exactly what they read. Anything else opens the session.
pub fn buttons(event: &WbEvent) -> Buttons {
    let WbEvent::Approval {
        request_id,
        tool,
        input,
        ..
    } = event
    else {
        return Buttons::default();
    };
    let open = |label| Buttons {
        shown: vec![(OPEN, label)],
        allows: None,
    };
    match tool.as_str() {
        "AskUserQuestion" => open("Answer"),
        "ExitPlanMode" => open("Review"),
        _ if shown_whole(tool, input) => Buttons {
            shown: vec![(ALLOW, "Allow once"), (OPEN, "Open")],
            allows: Some(request_id.clone()),
        },
        _ => open("Open"),
    }
}

/// Whether the body shows all of what `tool` asks: a one-line command or address of `ASK_CHARS` characters at most, with
/// nothing beside it that changes what runs, by the approval card's own rule. The body names no folder, so a request that
/// reports one opens the session.
fn shown_whole(tool: &str, input: &Value) -> bool {
    let key = match tool {
        "Bash" => "command",
        "WebFetch" => "url",
        _ => return false,
    };
    // The body reads this one field.
    let Some(text) = input.get(key).and_then(Value::as_str) else {
        return false;
    };
    complete_action(None, tool, input, None) == Some(text) && shows_whole_line(text.trim(), &cut(text, ASK_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_workbench::event::{TurnStatus, WbEvent};
    use serde_json::json;

    fn approval(tool: &str, input: Value) -> WbEvent {
        WbEvent::Approval {
            request_id: "r1".into(),
            tool_use_id: None,
            tool: tool.into(),
            input,
            description: None,
            suggestions: vec![],
            parent: None,
            feature: None,
        }
    }

    #[test]
    fn allow_once_only_for_what_the_body_shows_whole() {
        let allows = |tool: &str, input: Value| buttons(&approval(tool, input)).allows;
        assert_eq!(
            allows("Bash", json!({ "command": "cargo test" })).as_deref(),
            Some("r1")
        );
        assert_eq!(
            allows("WebFetch", json!({ "url": "https://example.com" })).as_deref(),
            Some("r1")
        );
        // A second line, or a cut one, would hide part of what is allowed.
        assert_eq!(allows("Bash", json!({ "command": "cd x\nrm -rf y" })), None);
        assert_eq!(allows("Bash", json!({ "command": "x".repeat(ASK_CHARS + 1) })), None);
        // An edit's change is not in the body.
        assert_eq!(allows("Edit", json!({ "file_path": "a.rs" })), None);
        assert_eq!(allows("mcp__linear__save_issue", json!({})), None);
        // Neither are a field that changes what runs, and a character that shows nothing.
        for (field, value) in [
            ("dangerouslyDisableSandbox", json!(true)),
            ("additionalPermissions", json!({ "network": true })),
            ("cwd", json!("/elsewhere")),
        ] {
            assert_eq!(
                allows("Bash", json!({ "command": "make", field: value })),
                None,
                "{field}"
            );
        }
        assert_eq!(allows("Bash", json!({ "command": "ls \u{202E}txt.x" })), None);
        // The body names only this tool, not its command.
        assert_eq!(allows("exec_command", json!({ "cmd": "ls" })), None);
        let shown = buttons(&approval("Bash", json!({ "command": "ls" }))).shown;
        assert_eq!(shown, vec![(ALLOW, "Allow once"), (OPEN, "Open")]);
    }

    #[test]
    fn a_question_or_a_plan_opens_and_a_turns_end_has_no_buttons() {
        assert_eq!(
            buttons(&approval("AskUserQuestion", json!({}))).shown,
            vec![(OPEN, "Answer")]
        );
        assert_eq!(
            buttons(&approval("ExitPlanMode", json!({}))).shown,
            vec![(OPEN, "Review")]
        );
        assert_eq!(buttons(&approval("Edit", json!({}))).shown, vec![(OPEN, "Open")]);
        let end = WbEvent::TurnEnd {
            turn_id: "t".into(),
            status: TurnStatus::Completed,
            cost_usd: None,
            duration_ms: 1,
            error: None,
            cursor: None,
        };
        assert_eq!(buttons(&end), Buttons::default());
    }
}
