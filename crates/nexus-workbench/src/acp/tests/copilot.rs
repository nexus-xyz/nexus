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
        ..SessionMcp::default()
    });
    let init = sent(&driver.open()).remove(0);
    let open = sent(&reply(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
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
fn native_shell_approval_event_keeps_the_input_with_no_shared_terminal() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus"]);
    for (id, raw) in [
        (
            "native",
            json!({"command":"nexus-recall","commands":["nexus-recall"],"args":["--help"]}),
        ),
        ("untyped", json!({"command":"nexus-recall","args":["--help"]})),
    ] {
        tool_update(
            &mut driver,
            id,
            json!({"title":"nexus-recall","kind":"execute","rawInput":{"command":"nexus-recall"}}),
        );
        let result = ask(
            &mut driver,
            id,
            json!({
                "toolCallId":id,"title":"nexus-recall","kind":"execute","rawInput":raw
            }),
        );
        let (tool, input, _) = approval(&result);
        assert_eq!((tool, input), ("Copilot tool", &raw), "{id}");
        assert!(!result.iter().any(|out| matches!(out, Out::Reply(_))));
    }
}

#[test]
fn structured_execute_approval_events_keep_the_input_and_fixed_title() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    let raw = json!({"args":["--version"],"cwd":"/work/fixture"});
    for title in ["AskUserQuestion", "ExitPlanMode", "nexus_app-request_user"] {
        let result = ask(
            &mut driver,
            title,
            json!({"toolCallId":title,"title":title,"kind":"execute","rawInput":raw}),
        );
        assert_eq!(approval(&result), ("Copilot tool", &raw, Some(title)));
        assert!(
            result
                .iter()
                .any(|out| matches!(out, Out::Event(WbEvent::Tool {name,input,..})
            if name == "Bash" && input == &raw))
        );
    }
}

#[test]
fn command_approvals_compare_folders_to_the_agent_process_directory() {
    for (case, directory, folder, expected) in [
        ("absent", Some("/work/repo"), None, "Bash"),
        ("same", Some("/work/repo"), Some("/work/repo"), "Bash"),
        ("different", Some("/work/repo"), Some("/elsewhere"), "Copilot tool"),
        ("worktree", Some("/work/worktree"), Some("/work/worktree"), "Bash"),
        (
            "project while in a worktree",
            Some("/work/worktree"),
            Some("/work/repo"),
            "Copilot tool",
        ),
        ("empty", Some("/work/repo"), Some(""), "Copilot tool"),
        ("relative", Some("/work/repo"), Some("repo"), "Copilot tool"),
        ("unknown", None, Some("/work/repo"), "Copilot tool"),
    ] {
        let mut driver = approval_driver(PermissionMode::Default, &[]);
        if let Some(directory) = directory {
            driver.agent_working_directory(std::path::Path::new(directory));
        }
        let mut input = json!({"command":"make check"});
        if let Some(folder) = folder {
            input["cwd"] = json!(folder);
        }
        let result = ask(
            &mut driver,
            "fixture",
            json!({"toolCallId":"fixture","kind":"execute","title":"Check","rawInput":input}),
        );
        let compact = json!({"command":"make check"});
        let expected_input = if expected == "Bash" { &compact } else { &input };
        assert_eq!(approval(&result), (expected, expected_input, Some("Check")), "{case}");
    }
}

#[test]
fn only_command_identifiers_found_in_the_command_use_the_compact_card() {
    let mut driver = approval_driver(PermissionMode::Default, &[]);
    for (id, command, commands, compact) in [
        ("recorded", "printf fixture", json!(["printf"]), true),
        ("several", "printf fixture | cat", json!(["printf", "cat"]), true),
        ("empty", "printf fixture", json!([]), true),
        ("different", "printf fixture", json!(["date"]), false),
        ("non-string", "printf fixture", json!(["printf", 42]), false),
        ("wrong type", "printf fixture", json!("printf"), false),
    ] {
        let input = json!({"command":command,"commands":commands});
        let result = ask(
            &mut driver,
            id,
            json!({"toolCallId":id,"kind":"execute","title":command,"rawInput":input}),
        );
        let plain = json!({"command":command});
        let expected = if compact {
            ("Bash", &plain)
        } else {
            ("Copilot tool", &input)
        };
        let (tool, shown, _) = approval(&result);
        assert_eq!((tool, shown), expected, "{id}");
    }
}

#[test]
fn title_only_tool_names_keep_the_generic_copilot_approval_event() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app", "fixture"]);
    let raw = json!({"command":"printf","args":["fixture"],"path":"/work/fixture"});
    for title in [
        "AskUserQuestion",
        "ExitPlanMode",
        "do_app_action",
        "mcp__nexus_app__do_app_action",
        "nexus_app-do_app_action",
        "fixture_do_app_action",
        "fixture/do_app_action",
        " AskUserQuestion ",
        "Bash",
        "exec_command",
        "Edit",
        "Write",
        "MultiEdit",
        "Read",
    ] {
        tool_update(
            &mut driver,
            title,
            json!({"title":"fixture-action","kind":"other","rawInput":{}}),
        );
        let result = ask(
            &mut driver,
            title,
            json!({"toolCallId":title,"title":title,"kind":"other","rawInput":raw}),
        );
        assert_eq!(approval(&result), ("Copilot tool", &raw, Some(title.trim())));
    }
}

#[test]
fn edit_approval_with_a_content_only_diff_keeps_the_input() {
    let mut driver = approval_driver(PermissionMode::Default, &[]);
    let raw = json!({"path":"/work/fixture","changes":[{"oldText":"before","newText":"after"}]});
    let result = ask(
        &mut driver,
        "edit",
        json!({"toolCallId":"edit","kind":"edit","title":"Edit","rawInput":raw,
            "content":[{"type":"diff","oldText":"before","newText":"after"}]}),
    );
    let (tool, input, _) = approval(&result);
    assert_eq!((tool, input), ("Copilot tool", &raw));
}

#[test]
fn sparse_permissions_keep_the_confirmed_tool_and_input() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    let raw = json!({"command":"echo fixture","cwd":"/work/fixture"});
    tool_update(
        &mut driver,
        "sparse",
        json!({"title":"nexus_app-terminal_run","kind":"execute","rawInput":raw}),
    );
    let out = ask(&mut driver, "sparse", json!({"toolCallId":"sparse"}));
    assert_eq!(
        approval(&out),
        ("mcp__nexus_app__terminal_run", &raw, Some("nexus_app-terminal_run"))
    );
}

#[test]
fn app_action_approval_events_keep_only_the_redacted_input() {
    let mut driver = approval_driver(PermissionMode::Default, &["nexus_app"]);
    let raw = json!({"id":"mcp.add","args":{"definition":{"headers":{"Authorization":"fixture"}}}});
    for (id, retained, expected_tool, expected_input) in [
        (
            "qualified",
            true,
            "mcp__nexus_app__do_app_action",
            json!({"id":"mcp.add"}),
        ),
        (
            "generic",
            false,
            "Copilot tool",
            json!({"id":"mcp.add","args":"[redacted]"}),
        ),
    ] {
        if retained {
            tool_update(
                &mut driver,
                id,
                json!({"title":"nexus_app-do_app_action","kind":"other","rawInput":{}}),
            );
        }
        let out = ask(
            &mut driver,
            id,
            json!({"toolCallId":id,"title":"do_app_action","kind":"other","rawInput":raw}),
        );
        let (tool, input, _) = approval(&out);
        assert_eq!((tool, input), (expected_tool, &expected_input));
        if !retained {
            assert!(out.iter().any(|out| matches!(
                out, Out::Event(WbEvent::Tool { name, input, .. })
                    if name == expected_tool && input == &expected_input
            )));
        }
    }
}

#[test]
fn some_mcp_names_cannot_be_represented_with_double_underscore_separators() {
    let mut driver = approval_driver(PermissionMode::Default, &["foo_", "other__notes", "plain"]);
    for (title, bare) in [
        ("foo_-run", "run"),
        ("other__notes-ping", "ping"),
        ("plain-_run", "_run"),
    ] {
        let result = request_permission(&mut driver, title, title, bare, &json!({}));
        let (tool, _, title) = approval(&result);
        assert_eq!((tool, title), ("Copilot tool", Some(bare)));
    }
}

#[test]
fn approval_events_keep_unambiguous_nexus_tools_and_full_external_input() {
    let mut driver = approval_driver(
        PermissionMode::Default,
        &["nexus_app", "nexus", "nexus_browser", "team-tools_read"],
    );
    for (id, server, name) in [
        ("app", "nexus_app", "terminal_run"),
        ("docs", "nexus", "search_nexus_docs"),
        ("browser", "nexus_browser", "browser_read"),
        ("external", "team-tools_read", "task-name_read"),
    ] {
        let args = json!({"command":"echo fixture", "mode":"fixture"});
        let result = request_permission(&mut driver, id, &format!("{server}-{name}"), name, &args);
        let expected = if id == "external" {
            "Copilot tool".into()
        } else {
            format!("mcp__{server}__{name}")
        };
        let (tool, input, _) = approval(&result);
        assert_eq!((tool, input), (expected.as_str(), &args));
    }
}

#[test]
fn default_asks_without_attributing_an_ambiguous_or_unknown_tool() {
    let mut driver = approval_driver(
        PermissionMode::Default,
        &["nexus_app", "nexus", "nexus_browser", "team", "team-tools_read"],
    );
    for (id, title, name) in [
        ("ambiguous", "team-tools_read-task", "tools_read-task"),
        ("unknown", "personal-read", "read"),
        ("app", "nexus_app-foreign", "foreign"),
        ("docs", "nexus-foreign", "foreign"),
        ("browser", "nexus_browser-foreign", "foreign"),
    ] {
        let result = request_permission(&mut driver, id, title, name, &json!({}));
        let (tool, _, title) = approval(&result);
        assert_eq!((tool, title), ("Copilot tool", Some(name)));
        assert!(!result.iter().any(|out| matches!(out, Out::Reply(_))));
    }
}

#[test]
fn plan_waits_for_the_person_and_sends_their_rejection() {
    let mut driver = approval_driver(PermissionMode::Plan, &["nexus_app"]);
    let result = request_permission(&mut driver, "unknown", "personal-read", "read", &json!({}));
    let request_id = result
        .iter()
        .find_map(|out| match out {
            Out::Event(WbEvent::Approval {
                request_id,
                tool,
                description: Some(title),
                ..
            }) if tool == "Copilot tool" && title == "read" => Some(request_id.clone()),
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
