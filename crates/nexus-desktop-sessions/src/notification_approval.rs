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
        WbEvent::Approval { tool, input, .. }
            if agent == Some(SessionAgent::Codex) && input["environmentId"].as_str() == Some("local") =>
        {
            // A local Codex command in its own folder needs no separate folder line.
            directory(input)
                .and_then(|_| session_folder())
                .and_then(|folder| complete_action(agent, tool, input, Some(&folder)))
        }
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

        for (key, replacement) in [("environmentId", Some(json!("other"))), ("cwd", None)] {
            let mut incomplete = event.clone();
            let WbEvent::Approval { input, .. } = &mut incomplete else {
                unreachable!();
            };
            let fields = input.as_object_mut().expect("recorded input");
            match replacement {
                Some(value) => {
                    fields.insert(key.into(), value);
                }
                None => {
                    fields.remove(key);
                }
            }
            let review = buttons(&incomplete, codex, || Some(folder.to_owned()));
            assert_eq!(review.allows, None, "{key}");
            assert_eq!(review.reviews.as_deref(), Some(request_id.as_str()), "{key}");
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
