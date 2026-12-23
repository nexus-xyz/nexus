//! Use the full-card formatter's action to check what a Desktop notification can show.

use nexus_desktop_transcript::permission_input::directory;
use nexus_desktop_transcript::prompts::preview::complete_action;
use nexus_workbench::event::{SessionAgent, WbEvent};

pub(crate) fn buttons(
    event: &WbEvent,
    agent: Option<SessionAgent>,
    session_folder: impl FnOnce() -> Option<String>,
) -> crate::notify::Buttons {
    let exact = match event {
        WbEvent::Approval { tool, input, .. } if matches!(tool.as_str(), "Bash" | "exec_command") => match agent {
            // A local Codex command in its own folder needs no separate folder line.
            Some(SessionAgent::Codex) => directory(input)
                .filter(|_| input["environmentId"].as_str() == Some("local"))
                .and_then(|_| session_folder())
                .and_then(|folder| complete_action(agent, tool, input, Some(&folder))),
            Some(_) => complete_action(agent, tool, input, None),
            None => None,
        },
        WbEvent::Approval { tool, input, .. } => complete_action(agent, tool, input, None),
        _ => None,
    };
    crate::notify::buttons(event, exact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_recorded_codex_notification_allows_once_in_its_session_folder() {
        use nexus_workbench::driver::{Out, Start};
        use nexus_workbench::event::PermissionMode;

        let fixture = include_str!("../../nexus-workbench/tests/fixtures/codex-0.164.0-nested-spawn.jsonl")
            .lines()
            .find(|line| line.contains(r#""method":"item/commandExecution/requestApproval""#))
            .expect("recorded approval");
        let request: serde_json::Value = serde_json::from_str(fixture).expect("recorded request");
        let params = &request["params"];
        let folder = params["cwd"].as_str().expect("recorded folder");
        let command = params["command"].as_str().expect("recorded command");
        let mut protocol = nexus_workbench::driver::protocol(
            SessionAgent::Codex,
            &Start {
                on_subscription: true,
                mode: PermissionMode::Default,
                model: None,
                effort: None,
                fast: false,
                native_id: "fixture",
                resume: false,
                fork: false,
                cwd: folder,
                rewind: None,
                rewind_required: false,
                instructions: None,
                prompt: None,
                name: None,
            },
        );
        let event = protocol
            .read(fixture)
            .into_iter()
            .find_map(|out| match out {
                Out::Event(event @ WbEvent::Approval { .. }) => Some(event),
                _ => None,
            })
            .expect("Codex approval");
        assert_eq!(
            crate::notify::message(&event, None),
            Some(format!("Wants to run: {command}"))
        );
        let WbEvent::Approval { request_id, .. } = &event else {
            unreachable!("only approval events are selected");
        };
        let codex = Some(SessionAgent::Codex);
        let matching = buttons(&event, codex, || Some(folder.to_owned()));
        assert_eq!(matching.allows.as_deref(), Some(request_id.as_str()));
        assert_eq!(matching.reviews, None);
        for (agent, own_folder) in [(codex, Some("/another/folder")), (codex, None), (None, Some(folder))] {
            let review = buttons(&event, agent, || own_folder.map(str::to_owned));
            assert_eq!(review.allows, None);
            assert_eq!(review.reviews.as_deref(), Some(request_id.as_str()));
        }

        for (agent, environment, reported_folder) in [
            (codex, None, None),
            (None, None, None),
            (codex, None, Some(folder)),
            (codex, Some("other"), Some(folder)),
            (codex, Some("local"), None),
        ] {
            let mut incomplete = event.clone();
            let WbEvent::Approval { input, .. } = &mut incomplete else {
                unreachable!();
            };
            let fields = input.as_object_mut().expect("recorded input");
            for (key, value) in [("environmentId", environment), ("cwd", reported_folder)] {
                if let Some(value) = value {
                    fields.insert(key.into(), json!(value));
                } else {
                    fields.remove(key);
                }
            }
            let review = buttons(&incomplete, agent, || Some(folder.to_owned()));
            let case = format!("{agent:?} in environment {environment:?}, folder {reported_folder:?}");
            assert_eq!(review.allows, None, "{case}");
            assert_eq!(review.reviews.as_deref(), Some(request_id.as_str()), "{case}");
        }
    }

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
            let buttons = buttons(&event, Some(SessionAgent::Claude), || None);
            assert_eq!(buttons.allows.as_deref(), quick.then_some("request"));
            assert_eq!(buttons.reviews.as_deref(), (!quick).then_some("request"));
        }
    }
}
