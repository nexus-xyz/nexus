//! Use the full-card formatter's action to check what a Desktop notification can show.

use nexus_desktop_transcript::prompts::preview::complete_action;
use nexus_workbench::event::WbEvent;

pub(crate) fn buttons(event: &WbEvent) -> crate::notify::Buttons {
    let exact = match event {
        WbEvent::Approval { tool, input, .. } => complete_action(None, tool, input, None),
        _ => None,
    };
    crate::notify::buttons(event, exact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_notification_uses_the_same_complete_action_as_the_card() {
        for (input, quick) in [
            (json!({"command": "make check"}), true),
            (json!({"command": "make", "args": ["check"]}), false),
            (json!({"command": "make check", "cwd": "/work"}), false),
        ] {
            let event = WbEvent::Approval {
                request_id: "request".into(),
                tool_use_id: None,
                tool: "Bash".into(),
                input,
                description: None,
                suggestions: Vec::new(),
                parent: None,
                feature: None,
            };
            let buttons = buttons(&event);
            assert_eq!(buttons.allows.as_deref(), quick.then_some("request"));
            assert_eq!(buttons.reviews.as_deref(), (!quick).then_some("request"));
        }
    }
}
