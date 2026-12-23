//! The whole action behind a one-line approval preview.

use nexus_session_types::event::SessionAgent;
use nexus_session_types::tool_rows::{COMMAND_KEYS, RequestFolder, request_folder};
use serde_json::Value;

use crate::permission_input::payload;

/// Text suitable for quick approval when the surface shows it whole and shows any reported folder.
pub fn complete_action<'a>(
    agent: Option<SessionAgent>,
    tool: &str,
    input: &'a Value,
    shown_folder: Option<&str>,
) -> Option<&'a str> {
    match tool {
        "Bash" | "exec_command" => {
            match request_folder(input) {
                RequestFolder::Absent => {}
                RequestFolder::Reported(folder) if Some(folder) == shown_folder => {}
                RequestFolder::Reported(_) | RequestFolder::Uncertain => return None,
            }
            let command = COMMAND_KEYS
                .iter()
                .find_map(|key| input.get(*key).and_then(Value::as_str))
                .or_else(|| input.as_str())?;
            (payload(agent, tool, input) == command).then_some(command)
        }
        "WebFetch" if input.as_object().is_some_and(|fields| fields.len() == 1) => input["url"].as_str(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission_input::directory;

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
}
