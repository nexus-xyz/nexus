//! The tools for the checks of a fan-out over the agents' MCP server, with `NEXUS_VERIFY_FAN_OUT` off, as a run meets
//! them by default.

use super::*;
use nexus_workbench::orchestra::verify_sessions::{NAME, STATUS};

async fn answer(at: &Endpoint, tool: &str, args: Value) -> Value {
    let call = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{"name":tool, "arguments":args}});
    let response = rpc(&post(at, &call).await);
    assert_eq!(response["result"]["isError"], false, "{response}");
    let text = response["result"]["content"][0]["text"].as_str().expect("JSON text");
    serde_json::from_str(text).expect("answer")
}

#[tokio::test]
async fn with_the_flag_off_check_is_refused_and_another_session_may_not_read_the_attempt() {
    let lead = lead_with("verify-sessions", timing(), "relay Plan the release").await;
    let s = &lead.s;
    let listed = rpc(&post(&lead.at, &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).await);
    let tools = listed["result"]["tools"].as_array().expect("tools");
    assert!(
        tools.iter().all(|tool| tool["name"] != NAME && tool["name"] != STATUS),
        "tools that can only refuse are not listed"
    );

    let child = start(s, &lead.id, SessionAgent::Claude, "Builder", "Count the notes").await;
    wait_for(&s.workbench, &child.id, |events| turn_ends(events).len() == 1).await;
    let own = answer(
        &lead.at,
        NAME,
        json!({"action": "check", "session_ids": [child.id], "script_id": "pass"}),
    )
    .await;
    assert_eq!(own["attempts"][0]["error"]["code"], "off", "{own}");
    let seen = answer(&lead.at, STATUS, json!({"action": "status", "session_ids": [child.id]})).await;
    assert_eq!(seen["attempts"][0]["state"], "never_checked", "{seen}");
    assert!(seen["attempts"][0]["head"].is_string(), "{seen}");

    root(s, new_root(&s.project, "Peer checks the plan")).await;
    let peer_launch = launched(s, |launch| endpoint(launch).is_some_and(|at| at.path != lead.at.path)).await;
    let peer = endpoint(&peer_launch).expect("peer endpoint");
    let other = answer(&peer, STATUS, json!({"action": "status", "session_ids": [child.id]})).await;
    assert_eq!(other["attempts"][0]["error"]["code"], "not_your_session", "{other}");

    end_relay(s, &lead.id).await;
    done(lead).await;
}
