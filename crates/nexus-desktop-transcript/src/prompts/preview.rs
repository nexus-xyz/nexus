//! The whole action behind a one-line approval preview.

pub use nexus_session_types::approval_preview::complete_action;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission_input::{directory, payload};
    use nexus_session_types::event::SessionAgent;
    use serde_json::Value;

    #[test]
    fn command_display_matches_the_phone_fixture() {
        let cases: Vec<Value> = serde_json::from_str(include_str!(
            "../../../nexus-session-types/fixtures/approval_preview.json"
        ))
        .expect("approval preview fixture");
        for case in cases {
            let agent = case["agent"].as_str().and_then(SessionAgent::parse);
            let tool = case["tool"].as_str().expect("tool");
            let input = &case["input"];
            let expected = case["command"].as_str();
            let shown_folder = case["folder"].as_str();
            assert_eq!(
                complete_action(agent, tool, input, shown_folder),
                expected,
                "{}",
                case["name"]
            );
            let shown = payload(agent, tool, input);
            if let Some(command) = expected {
                assert_eq!(shown, command, "{}", case["name"]);
                assert_eq!(directory(input), shown_folder, "{}", case["name"]);
            } else {
                assert_eq!(
                    shown,
                    serde_json::to_string_pretty(input).expect("input JSON"),
                    "{}",
                    case["name"]
                );
            }
        }
    }

    #[test]
    fn a_command_with_hidden_characters_is_read_in_its_card() {
        let hidden = serde_json::json!({"command": "ls \u{202E}txt.x"});
        assert_eq!(complete_action(None, "Bash", &hidden, None), None);
        let folder = serde_json::json!({"command": "ls", "cwd": "/wo\u{200B}rk"});
        assert_eq!(complete_action(None, "Bash", &folder, Some("/wo\u{200B}rk")), None);
        let emoji = serde_json::json!({"command": "echo 👩\u{200D}💻"});
        assert!(complete_action(None, "Bash", &emoji, None).is_some());
    }
}
