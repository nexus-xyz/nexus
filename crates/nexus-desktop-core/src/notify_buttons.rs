//! The buttons on a session's notification ([`crate::notify`]): "Allow once" for a command the body shows whole,
//! "Answer" for a question, "Review" for a plan, and "Open" otherwise. A turn's end has none: a click opens it.

use nexus_workbench::event::WbEvent;
use nexus_workbench::tool_rows::shows_whole_line;

use crate::notify_text::shown_action;

/// The button that allows the approval once, from the notification.
pub const ALLOW: &str = "allow";
/// The button that opens the session, as a click on the notification does.
pub const OPEN: &str = "open";

/// What a notification offers: its buttons, as (id, label), and the request "Allow once" answers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Buttons {
    pub shown: Vec<(&'static str, &'static str)>,
    pub allows: Option<String>,
    /// The tool request that opens in full when the preview is incomplete.
    pub reviews: Option<String>,
}

/// The buttons for `event`'s notification. "Allow once" comes only with a command or an address that the body shows
/// whole, on one line and uncut, so the person allows exactly what they read. Anything else opens the session.
pub fn buttons(event: &WbEvent, exact_action: Option<&str>) -> Buttons {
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
        ..Buttons::default()
    };
    match tool.as_str() {
        "AskUserQuestion" => open("Answer"),
        "ExitPlanMode" => open("Review"),
        _ if exact_action
            .zip(shown_action(tool, input))
            .is_some_and(|(exact, shown)| shows_whole_line(exact, &shown)) =>
        {
            Buttons {
                shown: vec![(ALLOW, "Allow once"), (OPEN, "Open")],
                allows: Some(request_id.clone()),
                reviews: None,
            }
        }
        _ => Buttons {
            reviews: Some(request_id.clone()),
            ..open("Open")
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify_text::ASK_CHARS;
    use nexus_workbench::event::{TurnStatus, WbEvent};
    use serde_json::{Value, json};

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
        let allows = |tool: &str, input: Value, exact: Option<&str>| buttons(&approval(tool, input), exact).allows;
        assert_eq!(
            allows("Bash", json!({ "command": "cargo test" }), Some("cargo test")).as_deref(),
            Some("r1")
        );
        assert_eq!(
            allows(
                "WebFetch",
                json!({ "url": "https://example.com" }),
                Some("https://example.com")
            )
            .as_deref(),
            Some("r1")
        );
        // A second line, or a cut one, would hide part of what is allowed.
        let multiline = "cd x\nrm -rf y";
        assert_eq!(allows("Bash", json!({ "command": multiline }), Some(multiline)), None);
        let long = "x".repeat(ASK_CHARS + 1);
        assert_eq!(allows("Bash", json!({ "command": long }), Some(&long)), None);
        assert_eq!(
            allows("Bash", json!({ "command": "git status", "cwd": "/work" }), None),
            None
        );
        // An edit's change is not in the body.
        assert_eq!(allows("Edit", json!({ "file_path": "a.rs" }), None), None);
        assert_eq!(allows("mcp__linear__save_issue", json!({}), None), None);
        let shown = buttons(&approval("Bash", json!({ "command": "ls" })), Some("ls")).shown;
        assert_eq!(shown, vec![(ALLOW, "Allow once"), (OPEN, "Open")]);
    }

    #[test]
    fn a_partial_command_notification_opens_the_approval_for_review() {
        for input in [
            json!({ "command": "make", "args": ["check"] }),
            json!({ "command": "make check", "dangerouslyDisableSandbox": true }),
            json!({ "command": "make check", "additionalPermissions": { "fileSystem": { "write": ["/work"] } } }),
        ] {
            let buttons = buttons(&approval("Bash", input.clone()), None);
            assert_eq!(buttons.allows, None, "{input}");
            assert_eq!(buttons.reviews.as_deref(), Some("r1"), "{input}");
            assert_eq!(buttons.shown, vec![(OPEN, "Open")], "{input}");
        }
    }

    #[test]
    fn a_question_or_a_plan_opens_and_a_turns_end_has_no_buttons() {
        assert_eq!(
            buttons(&approval("AskUserQuestion", json!({})), None).shown,
            vec![(OPEN, "Answer")]
        );
        assert_eq!(
            buttons(&approval("ExitPlanMode", json!({})), None).shown,
            vec![(OPEN, "Review")]
        );
        assert_eq!(buttons(&approval("Edit", json!({})), None).shown, vec![(OPEN, "Open")]);
        let end = WbEvent::TurnEnd {
            turn_id: "t".into(),
            status: TurnStatus::Completed,
            cost_usd: None,
            duration_ms: 1,
            error: None,
            cursor: None,
        };
        assert_eq!(buttons(&end, None), Buttons::default());
    }
}
