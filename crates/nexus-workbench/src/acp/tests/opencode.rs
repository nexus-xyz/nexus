use super::*;

const UNSUPPORTED: &str = "OpenCode takes only the reasoning levels its model lists.";

/// A refused `effort` option, at open and live, says what OpenCode accepts. The RPC message and its `data` stay off
/// the notice and the ack.
#[test]
fn a_refused_thinking_level_says_what_opencode_accepts() {
    let mut driver = Driver::new(
        &Start {
            effort: Some(Effort::Medium),
            ..start()
        },
        crate::harness::opencode::ACP_PROFILE,
    );
    driver.prompt("hello".into(), vec![]);
    let init = sent(&driver.open())[0]["id"].clone();
    let opened = driver.read(&json!({"jsonrpc":"2.0","id":init,"result":{"protocolVersion":1}}).to_string());
    let new = sent(&opened)[0]["id"].clone();
    let out = driver.read(&json!({"jsonrpc":"2.0","id":new,"result":{"sessionId":"session-1"}}).to_string());
    let [level]: [Value; 1] = sent(&out).try_into().expect("the opening level");
    assert_eq!(level["method"], "session/set_config_option");
    assert_eq!(level["params"]["configId"], "effort");
    assert_eq!(level["params"]["value"], "medium");
    let refused = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": level["id"],
            "error": {"code": -32602, "message": "Invalid params", "data": "a provider body that must not be shown"}
        })
        .to_string(),
    );
    assert_eq!(
        notices(&refused),
        [format!(
            "OpenCode did not take this session's thinking level: {UNSUPPORTED} This session uses its default."
        )]
    );
    assert_eq!(methods(&refused), ["session/prompt"]);

    let asked = sent(&driver.say(Say::Effort {
        request: "live".into(),
        effort: Some(Effort::High),
    }));
    assert_eq!(asked[0]["params"]["configId"], "effort");
    assert_eq!(asked[0]["params"]["value"], "high");
    let again = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": asked[0]["id"],
            "error": {"code": -32602, "message": "Invalid params", "data": "a provider body that must not be shown"}
        })
        .to_string(),
    );
    assert_eq!(
        again,
        [Out::Ack {
            request_id: "live".into(),
            error: Some(UNSUPPORTED.into())
        }]
    );
}

/// An auth failure or an internal error keeps the agent's message. Only invalid params means the level is not offered.
#[test]
fn another_error_on_a_thinking_level_keeps_the_message() {
    let mut driver = Driver::new(
        &Start {
            effort: Some(Effort::Medium),
            ..start()
        },
        crate::harness::opencode::ACP_PROFILE,
    );
    driver.prompt("hello".into(), vec![]);
    let init = sent(&driver.open())[0]["id"].clone();
    let opened = driver.read(&json!({"jsonrpc":"2.0","id":init,"result":{"protocolVersion":1}}).to_string());
    let new = sent(&opened)[0]["id"].clone();
    let out = driver.read(&json!({"jsonrpc":"2.0","id":new,"result":{"sessionId":"session-1"}}).to_string());
    let level = sent(&out)[0]["id"].clone();
    let refused = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": level,
            "error": {"code": -32603, "message": "Internal error"}
        })
        .to_string(),
    );
    assert_eq!(
        notices(&refused),
        ["OpenCode did not take this session's thinking level: Internal error".to_string()]
    );
    assert_eq!(methods(&refused), ["session/prompt"]);

    let asked = sent(&driver.say(Say::Effort {
        request: "live".into(),
        effort: Some(Effort::High),
    }));
    let again = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": asked[0]["id"],
            "error": {"code": -32603, "message": "Internal error"}
        })
        .to_string(),
    );
    assert_eq!(
        again,
        [Out::Ack {
            request_id: "live".into(),
            error: Some("Internal error".into())
        }]
    );
}
