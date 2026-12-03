use super::*;
use PermissionMode::{Auto, Default, Plan};

mod mcp;

fn open(mode: PermissionMode, resume: bool) -> (Driver, Value) {
    open_with_mcp(mode, resume, SessionMcp::default())
}

fn open_with_mcp(mode: PermissionMode, resume: bool, mcp: SessionMcp) -> (Driver, Value) {
    let mut driver = Driver::new(
        &Start {
            mode,
            resume,
            ..start()
        },
        crate::harness::grok::ACP_PROFILE,
    );
    driver.session_mcp(mcp);
    let id = sent(&driver.open())[0]["id"].clone();
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0", "id":id,
            "result":{
                "protocolVersion":1,
                "authMethods":[{"id":"grok.com"}],
                "agentCapabilities":{"loadSession":true,"mcpCapabilities":{"http":true,"sse":true}}
            }
        })
        .to_string(),
    );
    let [request]: [Value; 1] = sent(&out).try_into().expect("one session request");
    assert_eq!(request["method"], if resume { "session/load" } else { "session/new" });
    (driver, request)
}

fn answer_open(driver: &mut Driver, id: &Value, mode: PermissionMode) -> Value {
    let out = driver.read(&json!({"jsonrpc":"2.0","id":id,"result":{"sessionId":SESSION}}).to_string());
    let [request]: [Value; 1] = sent(&out).try_into().expect("one set_mode request");
    assert_eq!(request["method"], "session/set_mode");
    assert_eq!(request["params"]["modeId"], if mode == Plan { "plan" } else { "ask" });
    request["id"].clone()
}

#[test]
fn auto_sets_the_opening_flag_and_only_new_sessions_get_tool_rules() {
    for resume in [false, true] {
        for mode in [Default, Plan, Auto] {
            let (_, request) = open(mode, resume);
            let meta = &request["params"]["_meta"];
            assert_eq!(meta.get("autoMode"), (mode == Auto).then_some(&Value::Bool(true)));
            assert_eq!(meta.get("rules").is_some(), !resume);
        }
    }
}

#[test]
fn auto_holds_the_first_prompt_until_ask_is_confirmed_and_notices_only_on_create() {
    let notice = "Grok's Auto-review decides which commands run without asking. If Auto-review is off, Grok asks first. \
                  To enable it, set `enabled = true` under `[auto_mode]` in `~/.grok/config.toml`.";
    for resume in [false, true] {
        let (mut driver, open) = open(Auto, resume);
        assert!(sent(&driver.prompt("hello".into(), vec![])).is_empty());
        let id = answer_open(&mut driver, &open["id"], Auto);
        let out = driver.read(&reply(&id, None));
        assert_eq!(methods(&out), ["session/prompt"]);
        assert_eq!(driver.in_force.1, Auto);
        assert_eq!(notices(&out), if resume { vec![] } else { vec![notice.to_owned()] });

        let out = driver.say(Say::Mode {
            request: "same".into(),
            mode: Auto,
        });
        assert_eq!(methods(&out), ["session/set_mode"]);
        assert!(notices(&driver.read(&reply(&sent(&out)[0]["id"], None))).is_empty());
    }
}

#[test]
fn a_live_session_cannot_switch_into_or_out_of_auto() {
    for (started, picked) in [(Default, Auto), (Auto, Default), (Auto, Plan)] {
        let (mut driver, open) = open(started, false);
        let id = answer_open(&mut driver, &open["id"], started);
        driver.read(&reply(&id, None));
        let out = driver.say(Say::Mode {
            request: "change".into(),
            mode: picked,
        });
        assert_eq!(
            out,
            [Out::Ack {
                request_id: "change".into(),
                error: Some(
                    "Grok takes this permission mode only as it starts. Stop the session, then pick it.".into()
                ),
            }]
        );
        assert_eq!(driver.in_force.1, started);
    }
}

#[test]
fn a_reported_ask_mode_still_requires_auto_opening_confirmation() {
    let (mut driver, open) = open(Auto, false);
    assert!(sent(&driver.prompt("hello".into(), vec![])).is_empty());
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0", "id":open["id"],
            "result":{"sessionId":SESSION,"modes":{"currentModeId":"ask"}}
        })
        .to_string(),
    );
    assert_eq!(methods(&out), ["session/set_mode"]);
    let request = &sent(&out)[0];
    assert_eq!(request["params"]["modeId"], "ask");
    let update = driver.read(
        &json!({
            "jsonrpc":"2.0", "method":"session/update",
            "params":{
                "sessionId":SESSION,
                "update":{"sessionUpdate":"current_mode_update","currentModeId":"ask"}
            }
        })
        .to_string(),
    );
    assert!(sent(&update).is_empty());
    let out = driver.read(&reply(&request["id"], None));
    assert_eq!(methods(&out), ["session/prompt"]);
    assert_eq!(driver.in_force.1, Auto);
}
