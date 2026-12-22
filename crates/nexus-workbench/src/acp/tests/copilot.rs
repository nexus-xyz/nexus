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

#[test]
fn approval_cards_keep_the_names_of_unambiguous_mounted_servers() {
    let mut driver = Driver::new(&start(), ACP_PROFILE);
    driver.session_mcp(SessionMcp {
        servers: vec![
            json!({"name":"nexus_app"}),
            json!({"name":"nexus"}),
            json!({"name":"nexus_browser"}),
            json!({"name":"team-tools_read"}),
        ],
        ..SessionMcp::default()
    });
    let init = sent(&driver.open()).remove(0);
    let open = sent(&reply(&mut driver, &init, json!({"protocolVersion":1}))).remove(0);
    let mode = "https://agentclientprotocol.com/protocol/session-modes#agent";
    let config = json!({"configOptions":[{"id":"mode","currentValue":mode},{"id":"allow_all","currentValue":"off"}]});
    let mut opened = config.clone();
    opened["sessionId"] = json!(SESSION);
    let confirm = sent(&reply(&mut driver, &open, opened)).remove(0);
    assert_eq!(confirm["params"]["configId"], "allow_all");
    reply(&mut driver, &confirm, config);

    for (id, server, name) in [
        ("app", "nexus_app", "terminal_run"),
        ("docs", "nexus", "search_nexus_docs"),
        ("browser", "nexus_browser", "browser_read"),
        ("external", "team-tools_read", "task-name_read"),
    ] {
        let wire_name = format!("{server}-{name}");
        let args = json!({"mode":"fixture"});
        driver.read(
            &json!({
                "jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":{
                    "sessionUpdate":"tool_call","toolCallId":id,"title":wire_name,"kind":"other",
                    "status":"pending","rawInput":args,
                }}
            })
            .to_string(),
        );
        let result = driver.read(
            &json!({
                "jsonrpc":"2.0","id":id,"method":"session/request_permission","params":{
                    "sessionId":SESSION,"toolCall":{"toolCallId":id,"title":name,"kind":"other","rawInput":args},
                    "options":[{"kind":"allow_once","optionId":"allow","name":"Allow"}],
                }
            })
            .to_string(),
        );
        assert!(
            result
                .iter()
                .any(|out| matches!(out, Out::Event(WbEvent::Approval { tool, input, .. })
            if tool == &format!("mcp__{server}__{name}") && input == &args))
        );
    }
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
