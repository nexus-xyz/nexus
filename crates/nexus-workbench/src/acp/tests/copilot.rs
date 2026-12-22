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
fn the_permission_card_uses_the_tool_call_id_to_keep_the_server_name() {
    let mut driver = Driver::new(&start(), ACP_PROFILE);
    driver.session_mcp(SessionMcp {
        servers: vec![
            json!({"name":"team"}),
            json!({"name":"team-tools_read"}),
            json!({"name":"nexus_app"}),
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
