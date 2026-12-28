use super::*;

use crate::harness::copilot::ACP_PROFILE;
use nexus_agents::Copilot;

#[test]
fn copilot_modes_cross_plan_only_at_start() {
    for (started, next, restart) in [
        (PermissionMode::Default, PermissionMode::Plan, true),
        (PermissionMode::Plan, PermissionMode::Default, true),
        (PermissionMode::Plan, PermissionMode::Plan, false),
        (PermissionMode::Default, PermissionMode::Auto, false),
    ] {
        assert_eq!(Copilot.mode_change_requires_restart(started, next), restart);
    }
}

fn approval_driver(mode: PermissionMode, servers: &[&str]) -> Driver {
    let mut driver = Driver::new(&Start { mode, ..start() }, ACP_PROFILE);
    driver.session_mcp(SessionMcp {
        servers: servers.iter().map(|name| json!({"name":name})).collect(),
        app_servers: crate::mcp_servers::AppServers {
            nexus: servers.contains(&"nexus"),
            browser: servers.contains(&"nexus_browser"),
            session_tools: servers.contains(&"nexus_app").then_some(crate::orchestra::Toolsets {
                terminal: true,
                crew: true,
                app: crate::orchestra::AppActions::Full,
                ..crate::orchestra::Toolsets::default()
            }),
            ..crate::mcp_servers::AppServers::default()
        },
        ..SessionMcp::default()
    });
    let init = sent(&driver.open()).remove(0);
    let init = reply(
        &mut driver,
        &init,
        json!({"protocolVersion":1,"agentCapabilities":{"mcpCapabilities":{"http":true}}}),
    );
    let open = sent(&init)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no session/new: {init:?}"));
    let native = if mode == PermissionMode::Plan { "plan" } else { "agent" };
    let mode_id = format!("https://agentclientprotocol.com/protocol/session-modes#{native}");
    let allow_all = if mode == PermissionMode::BypassPermissions {
        "on"
    } else {
        "off"
    };
    let config =
        json!({"configOptions":[{"id":"mode","currentValue":mode_id},{"id":"allow_all","currentValue":allow_all}]});
    let mut opened = config.clone();
    opened["sessionId"] = json!(SESSION);
    let confirm = sent(&reply(&mut driver, &open, opened)).remove(0);
    assert_eq!(confirm["params"]["configId"], "allow_all");
    assert_eq!(confirm["params"]["value"], allow_all);
    reply(&mut driver, &confirm, config);
    driver
}

fn request_permission(driver: &mut Driver, id: &str, wire_name: &str, name: &str, args: &Value) -> Vec<Out> {
    tool_update(driver, id, json!({"title":wire_name,"kind":"other","rawInput":{}}));
    ask(
        driver,
        id,
        json!({"toolCallId":id,"title":name,"kind":"other","rawInput":args}),
    )
}

fn ask(driver: &mut Driver, id: &str, call: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0","id":id,"method":"session/request_permission","params":{
                "sessionId":SESSION,"toolCall":call,
                "options":[
                    {"kind":"allow_once","optionId":"allow","name":"Allow"},
                    {"kind":"reject_once","optionId":"reject","name":"Reject"},
                ],
            }
        })
        .to_string(),
    )
}

fn approval(outputs: &[Out]) -> (&str, &Value, Option<&str>) {
    let mut events = outputs.iter().filter_map(|out| match out {
        Out::Event(WbEvent::Approval {
            tool,
            input,
            description,
            ..
        }) => Some((tool.as_str(), input, description.as_deref())),
        _ => None,
    });
    let approval = events.next().expect("expected an approval event");
    assert!(events.next().is_none(), "expected only one approval event");
    approval
}

fn tool_update(driver: &mut Driver, id: &str, mut update: Value) -> Vec<Out> {
    update["sessionUpdate"] = json!("tool_call");
    update["toolCallId"] = json!(id);
    update["status"] = json!("pending");
    driver.read(
        &json!({
            "jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":update}
        })
        .to_string(),
    )
}

#[test]
fn qualified_mcp_updates_and_native_calls_keep_their_display_names() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app", "nexus"]);
    for (id, update, expected) in [
        (
            "mcp-read",
            json!({"title":"nexus_app-list_sessions","kind":"read","rawInput":{}}),
            "mcp__nexus_app__list_sessions",
        ),
        (
            "mcp-run",
            json!({"title":"nexus_app-terminal_run","kind":"execute","rawInput":{"command":"echo fixture"}}),
            "mcp__nexus_app__terminal_run",
        ),
        (
            "native-read",
            json!({"title":"Viewing nexus-search_nexus_docs","kind":"read","locations":[{"path":"nexus-search_nexus_docs"}]}),
            "Read",
        ),
        (
            "native-run",
            json!({"title":"echo fixture","kind":"execute","rawInput":{"command":"echo fixture"}}),
            "Bash",
        ),
    ] {
        let out = tool_update(&mut driver, id, update);
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Event(WbEvent::Tool { name, .. }) if name == expected)),
            "{id}"
        );
    }
}

#[test]
fn native_shell_approval_shows_the_command_fields_and_the_run_folder() {
    use crate::event::REVIEW_FULL_APPROVAL_FEATURE;

    let mut driver = approval_driver(PermissionMode::Default, &[]);
    driver.agent_working_directory(std::path::Path::new("/work/worktree"));
    for (id, title, input, expected) in [
        (
            "recorded",
            "touch preview-check",
            json!({"command":"touch preview-check","commands":["touch"]}),
            json!({"command":"touch preview-check","commands":["touch"],"cwd":"/work/worktree"}),
        ),
        (
            "different-folder",
            "make",
            json!({"command":"make","args":["check"],"env":{"MODE":"test"},"cwd":"/elsewhere"}),
            json!({"command":"make","args":["check"],"env":{"MODE":"test"},"cwd":"/elsewhere"}),
        ),
        (
            "title-is-a-label",
            "Build the project",
            json!({"command":"make check"}),
            json!({"command":"make check","cwd":"/work/worktree"}),
        ),
    ] {
        let result = ask(
            &mut driver,
            id,
            json!({"toolCallId":id,"title":title,"kind":"execute","rawInput":input}),
        );
        assert_eq!(approval(&result), ("Copilot tool", &expected, Some(title)));
        assert_eq!(approval_feature(&result), Some(REVIEW_FULL_APPROVAL_FEATURE));
    }
}

#[test]
fn an_execute_approval_needs_a_command_and_a_folder() {
    use crate::event::DENY_ONLY_APPROVAL_FEATURE;

    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    for (id, title, input) in [
        ("missing-command", "Build", json!({"cwd":"/work"})),
        (
            "named-tool-without-command",
            "nexus_app-terminal_run",
            json!({"cwd":"/work"}),
        ),
        ("blank-command", "Build", json!({"command":" ","cwd":"/work"})),
        ("missing-folder", "Build", json!({"command":"make"})),
        ("blank-folder", "Build", json!({"command":"make","cwd":" "})),
        (
            "different-folders",
            "Build",
            json!({"command":"make","workdir":"/one","cwd":"/two"}),
        ),
    ] {
        let result = ask(
            &mut driver,
            id,
            json!({"toolCallId":id,"title":title,"kind":"execute","rawInput":input}),
        );
        assert_eq!(approval_feature(&result), Some(DENY_ONLY_APPROVAL_FEATURE), "{id}");
    }
}

#[test]
fn explicit_execute_approval_without_a_usable_call_id_needs_a_command() {
    use crate::event::DENY_ONLY_APPROVAL_FEATURE;

    let mut driver = approval_driver(PermissionMode::Default, &[]);
    let mut call = json!({"title":"Build","kind":"execute","rawInput":{"cwd":"/work"}});
    let absent = ask(&mut driver, "absent-id", call.clone());
    assert_eq!(approval_feature(&absent), Some(DENY_ONLY_APPROVAL_FEATURE));

    call["toolCallId"] = json!(42);
    let invalid = ask(&mut driver, "invalid-id", call);
    assert_eq!(approval_feature(&invalid), Some(DENY_ONLY_APPROVAL_FEATURE));
}

#[test]
fn explicit_edit_approval_without_a_call_id_needs_a_diff() {
    let mut driver = approval_driver(PermissionMode::Default, &[]);
    let result = ask(
        &mut driver,
        "edit",
        json!({"title":"Update file","kind":"edit","rawInput":{"fileName":"/work/one.txt"}}),
    );
    assert_eq!(
        approval_feature(&result),
        Some(crate::event::DENY_ONLY_APPROVAL_FEATURE)
    );
}

fn approval_feature(result: &[Out]) -> Option<&str> {
    result.iter().find_map(|event| match event {
        Out::Event(WbEvent::Approval { feature, .. }) => feature.as_deref(),
        _ => None,
    })
}

#[test]
fn shell_and_edit_titles_cannot_change_the_approval_input() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    for (kind, input) in [
        (
            "execute",
            json!({"command":"printf fixture","cwd":"/work","id":"mcp.add","args":{"fixture":"shown"}}),
        ),
        (
            "edit",
            json!({"fileName":"/work/example.txt","diff":"+fixture","id":"mcp.add","args":{"fixture":"shown"}}),
        ),
    ] {
        for title in [
            "do_app_action",
            "nexus_app-do_app_action",
            "AskUserQuestion",
            "Bash",
            "Edit",
        ] {
            let id = format!("{kind}-{title}");
            let result = ask(
                &mut driver,
                &id,
                json!({"toolCallId":id,"title":title,"kind":kind,"rawInput":input}),
            );
            assert_eq!(approval(&result), ("Copilot tool", &input, Some(title)));
            assert_eq!(
                approval_feature(&result),
                Some(crate::event::REVIEW_FULL_APPROVAL_FEATURE)
            );
        }
    }
}

#[test]
fn each_edit_approval_shows_that_requests_file_and_diff() {
    use crate::event::REVIEW_FULL_APPROVAL_FEATURE;

    let mut driver = approval_driver(PermissionMode::Default, &[]);
    for file in ["one.txt", "two.txt"] {
        let raw =
            json!({"fileName":format!("/work/{file}"),"diff":format!("diff --git a/{file} b/{file}\n-one\n+two")});
        let out = ask(
            &mut driver,
            file,
            json!({"toolCallId":"multi-edit","kind":"edit","title":"Update file","rawInput":raw,
                "locations":[{"path":raw["fileName"]}]}),
        );
        assert_eq!(approval(&out), ("Copilot tool", &raw, Some("Update file")));
        assert_eq!(approval_feature(&out), Some(REVIEW_FULL_APPROVAL_FEATURE));
    }
}

#[test]
fn missing_input_does_not_take_the_earlier_calls_arguments() {
    use crate::event::DENY_ONLY_APPROVAL_FEATURE;

    let mut driver = approval_driver(PermissionMode::Default, &[]);
    tool_update(
        &mut driver,
        "sparse",
        json!({"title":"Fixture","kind":"execute",
        "rawInput":{"command":"touch fixture","cwd":"/work"}}),
    );
    let out = ask(&mut driver, "sparse", json!({"toolCallId":"sparse"}));
    assert_eq!(approval(&out).1, &json!("Copilot did not send what will run."));
    assert_eq!(approval_feature(&out), Some(DENY_ONLY_APPROVAL_FEATURE));
}

#[test]
fn genuine_app_actions_use_the_configured_name_and_current_masking() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    let input = json!({"id":"mcp.add","args":{"definition":{"headers":{"Authorization":"fixture"}}}});
    for (id, title, prior_update, report_kind) in [
        ("retained", "do_app_action", true, true),
        ("bare-without-kind", "do_app_action", true, false),
        ("qualified-without-kind", "nexus_app-do_app_action", true, false),
        ("first", "nexus_app-do_app_action", false, true),
    ] {
        if prior_update {
            tool_update(
                &mut driver,
                id,
                json!({"title":"nexus_app-do_app_action","kind":"other","rawInput":{}}),
            );
        }
        let mut frame = json!({"toolCallId":id,"title":title,"rawInput":input});
        if report_kind {
            frame["kind"] = json!("other");
        }
        let result = ask(&mut driver, id, frame);
        assert_eq!(
            approval(&result),
            (
                "mcp__nexus_app__do_app_action",
                &json!({"id":"mcp.add"}),
                Some("nexus_app-do_app_action")
            )
        );
    }
}

#[test]
fn a_wrong_shaped_action_approval_keeps_the_full_request() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    let input = json!({"id":"mcp.add","args":{"fixture":"shown"},"extra":"shown too"});
    let out = ask(
        &mut driver,
        "different-shape",
        json!({"toolCallId":"different-shape","title":"nexus_app-do_app_action","kind":"other","rawInput":input}),
    );
    assert_eq!(
        approval(&out),
        ("Copilot tool", &input, Some("nexus_app-do_app_action"))
    );
}

#[test]
fn approval_uses_exact_mounted_identities_and_keeps_all_arguments() {
    let mut driver = approval_driver(
        PermissionMode::Default,
        &["nexus_app", "nexus", "nexus_browser", "production", "staging"],
    );
    for (id, server, name, known) in [
        ("app", "nexus_app", "terminal_run", true),
        ("docs", "nexus", "search_nexus_docs", true),
        ("browser", "nexus_browser", "browser_read", true),
        ("prod", "production", "deploy", false),
        ("stage", "staging", "deploy", false),
    ] {
        let input = json!({"label":"fixture","options":{"format":"plain","limit":2}});
        let reported = format!("{server}-{name}");
        let result = request_permission(&mut driver, id, &reported, name, &input);
        let expected = if known {
            format!("mcp__{server}__{name}")
        } else {
            "Copilot tool".into()
        };
        assert_eq!(approval(&result), (expected.as_str(), &input, Some(reported.as_str())));
        assert_eq!(
            approval_feature(&result),
            Some(crate::event::REVIEW_FULL_APPROVAL_FEATURE)
        );
    }
}

#[test]
fn ambiguous_and_unmounted_titles_keep_the_full_input_without_attribution() {
    let input = json!({"path":"/work/readme","options":{"format":"plain"}});
    let mut driver = approval_driver(PermissionMode::Default, &["prod", "stage"]);
    for title in ["deploy", "nexus_app-do_app_action", "prod-deploy", "unmounted-lint"] {
        let result = ask(
            &mut driver,
            title,
            json!({"toolCallId":title,"title":title,"kind":"other","rawInput":input}),
        );
        assert_eq!(approval(&result), ("Copilot tool", &input, Some(title)));
        assert_eq!(
            approval_feature(&result),
            Some(crate::event::REVIEW_FULL_APPROVAL_FEATURE)
        );
    }
}

#[test]
fn plan_waits_for_the_person_and_sends_their_rejection() {
    let mut driver = approval_driver(PermissionMode::Plan, &["nexus_app"]);
    let input = json!({"path":"README.md"});
    let result = request_permission(&mut driver, "unknown", "personal-read", "read", &input);
    assert_eq!(
        approval_feature(&result),
        Some(crate::event::REVIEW_FULL_APPROVAL_FEATURE)
    );
    let request_id = result
        .iter()
        .find_map(|out| match out {
            Out::Event(WbEvent::Approval {
                request_id,
                tool,
                description: Some(title),
                input: shown,
                ..
            }) if tool == "Copilot tool" && title == "personal-read" && shown == &input => Some(request_id.clone()),
            _ => None,
        })
        .expect("Plan asks about the unknown tool");
    assert!(!result.iter().any(|out| matches!(out, Out::Reply(_))));
    let rejected = driver.say(Say::Deny {
        request_id,
        message: None,
    });
    let [Out::Reply(line)] = rejected.as_slice() else {
        panic!("expected one permission reply");
    };
    let message: Value = serde_json::from_str(line).expect("JSON permission reply");
    assert_eq!(message["id"], "unknown");
    assert_eq!(
        message["result"],
        json!({"outcome":{"outcome":"selected","optionId":"reject"}})
    );
}

#[test]
fn full_access_confirms_allow_all_on() {
    approval_driver(PermissionMode::BypassPermissions, &["nexus_app"]);
}

fn reply(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string())
}

#[test]
fn a_required_model_refusal_closes_before_a_late_mode_reply_can_send_the_option() {
    let mut driver = Copilot.protocol(&Start {
        model: Some("wanted"),
        mode: PermissionMode::Plan,
        ..start()
    });
    let init = sent(&driver.open()).remove(0);
    let out = driver.read(&json!({"jsonrpc":"2.0","id":init["id"],"result":{"protocolVersion":1}}).to_string());
    let open = sent(&out).remove(0);
    assert!(
        driver
            .say(Say::User {
                text: "waiting".into(),
                images: vec![]
            })
            .is_empty()
    );

    let out = driver.read(
        &json!({"jsonrpc":"2.0","id":open["id"],"result":{
            "sessionId":SESSION,"configOptions":[
                {"id":"mode","currentValue":"https://agentclientprotocol.com/protocol/session-modes#agent"},
                {"id":"allow_all","currentValue":"off"},
                {"id":"model","currentValue":"present","options":[{"value":"present"},{"value":"wanted"}]},
            ]
        }})
        .to_string(),
    );
    assert_eq!(methods(&out), ["session/set_config_option", "session/set_mode"]);
    let requests = sent(&out);
    let refused = driver.read(
        &json!({"jsonrpc":"2.0","id":requests[0]["id"],
            "error":{"code":-32602,"message":"model refused"}
        })
        .to_string(),
    );
    assert!(
        matches!(&refused[..], [Out::Event(WbEvent::Error { text, .. }), Out::Close]
        if text == "GitHub Copilot could not select this session's requested model.")
    );
    let late = driver.read(&json!({"jsonrpc":"2.0","id":requests[1]["id"],"result":{}}).to_string());
    assert!(late.is_empty());
}
