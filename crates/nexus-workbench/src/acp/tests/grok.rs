use super::*;
use PermissionMode::{Auto, Default, Plan};

fn open(mode: PermissionMode, resume: bool) -> (Driver, Value) {
    let mut driver = Driver::new(
        &Start {
            mode,
            resume,
            ..start()
        },
        crate::harness::grok::ACP_PROFILE,
    );
    let id = sent(&driver.open())[0]["id"].clone();
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0", "id":id,
            "result":{
                "protocolVersion":1,
                "authMethods":[{"id":"grok.com"}],
                "agentCapabilities":{"loadSession":true}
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
fn auto_is_the_only_mode_that_sends_the_opening_flag() {
    for resume in [false, true] {
        for (mode, meta) in [
            (Default, json!({})),
            (Plan, json!({})),
            (Auto, json!({"autoMode":true})),
        ] {
            let (_, request) = open(mode, resume);
            assert_eq!(request["params"]["_meta"], meta, "{mode:?}, resume={resume}");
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

fn session_options() -> Value {
    json!({
        "sessionId": SESSION,
        "configOptions": [
            {
                "id": "model",
                "name": "Model",
                "type": "select",
                "currentValue": "grok-4.7",
                "options": [
                    {"value": "grok-4.7"},
                    {"value": "grok-4.7-build-fast"},
                    {"value": "grok-4.6"},
                    {"value": "grok-4.5"}
                ]
            },
            {
                "id": "reasoning_effort",
                "name": "Reasoning Effort",
                "category": "thought_level",
                "type": "select",
                "currentValue": "high",
                "options": [
                    {"value": "xhigh"},
                    {"value": "high"},
                    {"value": "medium"},
                    {"value": "low"}
                ]
            }
        ]
    })
}

fn open_level(effort: Option<Effort>) -> (Driver, Value) {
    let mut driver = Driver::new(&Start { effort, ..start() }, crate::harness::grok::ACP_PROFILE);
    let id = sent(&driver.open())[0]["id"].clone();
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0", "id":id,
            "result":{
                "protocolVersion":1,
                "authMethods":[{"id":"grok.com"}],
                "agentCapabilities":{"loadSession":true}
            }
        })
        .to_string(),
    );
    let [request]: [Value; 1] = sent(&out).try_into().expect("one session request");
    assert_eq!(request["method"], "session/new");
    (driver, request)
}

fn config_set(requests: &[Value]) -> &Value {
    requests
        .iter()
        .find(|request| request["method"] == "session/set_config_option")
        .expect("reasoning effort")
}

/// Opening at High sets `reasoning_effort` before the first prompt. A later change sends it again. Default restores
/// the `currentValue` the session reported when it opened.
#[test]
fn high_is_set_before_the_first_prompt_and_again_when_it_changes() {
    let (mut driver, new) = open_level(Some(Effort::High));
    assert!(sent(&driver.prompt("hello".into(), vec![])).is_empty());
    let out = driver.read(&json!({"jsonrpc":"2.0","id":new["id"],"result":session_options()}).to_string());
    let requests = sent(&out);
    assert!(requests.iter().any(|request| request["method"] == "session/set_mode"));
    let level = config_set(&requests);
    assert_eq!(level["params"]["configId"], "reasoning_effort");
    assert_eq!(level["params"]["value"], "high");
    assert!(!methods(&out).iter().any(|method| method == "session/prompt"));
    let mode_id = requests
        .iter()
        .find(|request| request["method"] == "session/set_mode")
        .expect("mode")["id"]
        .clone();
    let level_id = level["id"].clone();
    assert!(
        !methods(&driver.read(&reply(&mode_id, None)))
            .iter()
            .any(|method| method == "session/prompt")
    );
    assert_eq!(methods(&driver.read(&reply(&level_id, None))), ["session/prompt"]);

    let changed = sent(&driver.say(Say::Effort {
        request: "live".into(),
        effort: Some(Effort::Medium),
    }));
    assert_eq!(changed[0]["method"], "session/set_config_option");
    assert_eq!(changed[0]["params"]["configId"], "reasoning_effort");
    assert_eq!(changed[0]["params"]["value"], "medium");
    let taken = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": changed[0]["id"],
            "result": {"configOptions": session_options()["configOptions"]}
        })
        .to_string(),
    );
    assert_eq!(
        taken,
        [Out::Ack {
            request_id: "live".into(),
            error: None
        }]
    );
    let update = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "method":"session/update",
            "params":{
                "sessionId": SESSION,
                "update": {"sessionUpdate": "config_option_update", "configOptions": []}
            }
        })
        .to_string(),
    );
    assert!(sent(&update).is_empty());

    let back = sent(&driver.say(Say::Effort {
        request: "default".into(),
        effort: None,
    }));
    assert_eq!(back[0]["params"]["configId"], "reasoning_effort");
    assert_eq!(back[0]["params"]["value"], "high");
}

/// A level the running model refuses is an error on the request. The session stays open.
#[test]
fn a_refused_reasoning_effort_acks_the_error() {
    let (mut driver, new) = open_level(None);
    let out = driver.read(&json!({"jsonrpc":"2.0","id":new["id"],"result":session_options()}).to_string());
    let mode_id = sent(&out)
        .iter()
        .find(|request| request["method"] == "session/set_mode")
        .expect("mode")["id"]
        .clone();
    driver.read(&reply(&mode_id, None));
    let asked = sent(&driver.say(Say::Effort {
        request: "x".into(),
        effort: Some(Effort::Xhigh),
    }));
    assert_eq!(asked[0]["params"]["configId"], "reasoning_effort");
    assert_eq!(asked[0]["params"]["value"], "xhigh");
    let refused = driver.read(
        &json!({
            "jsonrpc":"2.0",
            "id": asked[0]["id"],
            "error": {"code": -32602, "message": "Invalid params", "data": "unknown reasoning_effort value"}
        })
        .to_string(),
    );
    assert_eq!(
        refused,
        [Out::Ack {
            request_id: "x".into(),
            error: Some("Invalid params: unknown reasoning_effort value".into())
        }]
    );
    let again = sent(&driver.say(Say::Effort {
        request: "again".into(),
        effort: Some(Effort::Low),
    }));
    assert_eq!(again[0]["params"]["value"], "low");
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
