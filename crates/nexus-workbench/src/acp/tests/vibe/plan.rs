use super::*;
use crate::event::SessionAgent;

fn say(driver: &mut dyn Protocol, text: &str) -> Vec<Out> {
    driver.say(Say::User {
        text: text.into(),
        images: vec![],
    })
}

fn checking(resume: bool) -> (Box<dyn Protocol>, Value) {
    let start = Start {
        native_id: SESSION,
        resume,
        ..start()
    };
    let mut driver = crate::driver::protocol(SessionAgent::Vibe, &start);
    assert!(say(driver.as_mut(), "first prompt").is_empty());
    let open = begin(driver.as_mut(), true);
    let opening = if resume { "session/load" } else { "session/new" };
    assert_eq!(methods(&open), [opening]);
    let mut state = config("ask", "fake", "off", &["off"]);
    if !resume {
        state["sessionId"] = json!(SESSION);
    }
    let out = reply(driver.as_mut(), &sent(&open)[0], state);
    assert_eq!(methods(&out), ["_account/read"]);
    assert_eq!(out.iter().any(|out| matches!(out, Out::Init { .. })), resume);
    let check = request(&out, "_account/read");
    assert_eq!(check["params"], json!({"sessionId": SESSION}));
    (driver, check)
}

#[test]
fn api_access_refuses_before_a_prompt_on_new_and_resumed_sessions() {
    for resume in [false, true] {
        let (mut driver, check) = checking(resume);
        let out = reply(
            driver.as_mut(),
            &check,
            json!({"plan": {"kind": "api"}, "api_key": "fixture"}),
        );
        assert!(
            matches!(
                out.as_slice(),
                [Out::Event(WbEvent::Error { text, detail: None, .. }), Out::Terminate]
                    if text.contains("Mistral Vibe is using API access") && text.contains("vibe --setup")
                        && !text.contains("fixture")
            ),
            "{out:?}"
        );
        assert!(say(driver.as_mut(), "later message").is_empty());
    }
}

#[test]
fn plans_and_unknown_kinds_allow_the_first_prompt() {
    for kind in [json!("chat"), json!("mistral_code"), json!("unknown"), Value::Null] {
        let (mut driver, check) = checking(false);
        let account = if kind.is_null() {
            json!({"plan": {}})
        } else {
            json!({"plan": {"kind": kind}})
        };
        let out = reply(driver.as_mut(), &check, account);
        assert!(matches!(
            out.as_slice(),
            [Out::Init { native_id, .. }, Out::Reply(_)] if native_id == SESSION
        ));
        assert_eq!(methods(&out), ["session/prompt"]);
        reply(driver.as_mut(), &sent(&out)[0], json!({"stopReason": "end_turn"}));
        assert_eq!(methods(&say(driver.as_mut(), "next prompt")), ["session/prompt"]);
    }
}

#[test]
fn an_account_read_error_allows_the_first_prompt() {
    let (mut driver, check) = checking(false);
    let out = driver.read(&json!({"jsonrpc":"2.0", "id":check["id"], "error":{"code": -32601}}).to_string());
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[tokio::test(start_paused = true)]
async fn an_account_read_timeout_allows_the_first_prompt_and_ignores_a_late_reply() {
    let (mut driver, check) = checking(false);
    let now = tokio::time::Instant::now();
    let until = driver.wake_at(now).expect("account read deadline");
    assert!(driver.quiet().is_empty());
    tokio::time::advance(until - now).await;
    assert_eq!(methods(&driver.quiet()), ["session/prompt"]);
    assert!(reply(driver.as_mut(), &check, json!({"plan": {"kind": "api"}})).is_empty());
}

#[tokio::test(start_paused = true)]
async fn api_access_refuses_until_the_driver_releases_the_timeout() {
    let (mut driver, check) = checking(false);
    let now = tokio::time::Instant::now();
    let until = driver.wake_at(now).expect("account read deadline");
    tokio::time::advance(until - now).await;
    let out = reply(driver.as_mut(), &check, json!({"plan": {"kind": "api"}}));
    assert!(matches!(
        out.as_slice(),
        [Out::Event(WbEvent::Error { .. }), Out::Terminate]
    ));
}

#[test]
fn mode_updates_during_the_account_read_are_applied_on_new_and_resumed_sessions() {
    for resume in [false, true] {
        let (mut driver, check) = checking(resume);
        let update = json!({"jsonrpc":"2.0", "method":"session/update", "params": {
            "sessionId": SESSION, "update": {
                "sessionUpdate": "current_mode_update", "currentModeId": "ask",
                "modes": {"availableModes": [{"id": "ask"}]}
            }
        }});
        assert!(driver.read(&update.to_string()).is_empty());
        let mode = driver.say(Say::Mode {
            request: "change".into(),
            mode: PermissionMode::AcceptEdits,
        });
        assert!(matches!(mode.as_slice(), [Out::Ack { error: Some(_), .. }]));
        assert_eq!(
            methods(&reply(driver.as_mut(), &check, json!({"plan": {"kind": "chat"}}))),
            ["session/prompt"]
        );
    }
}

#[test]
fn stop_during_the_account_read_sends_only_the_replacement_prompt() {
    let (mut driver, check) = checking(false);
    assert_eq!(
        driver.say(Say::Interrupt { request: "stop".into() }),
        [Out::ProtocolWake]
    );
    assert!(matches!(
        say(driver.as_mut(), "replacement").as_slice(),
        [Out::TurnQueued(_)]
    ));
    assert!(reply(driver.as_mut(), &check, json!({"plan": {"kind": "chat"}})).is_empty());
    let stopped = driver.quiet();
    assert!(stopped.windows(2).any(|pair| matches!(
        pair,
        [Out::Init { native_id, .. }, Out::Result { interrupted: true, .. }] if native_id == SESSION
    )));
    assert!(!methods(&stopped).iter().any(|method| method == "session/prompt"));
    let replacement = request(&stopped, "_account/read");
    assert_ne!(check["id"], replacement["id"]);
    let out = reply(driver.as_mut(), &replacement, json!({"plan": {"kind": "chat"}}));
    assert_eq!(methods(&out), ["session/prompt"]);
    assert!(matches!(out.as_slice(), [Out::Reply(_)]));
    assert_eq!(sent(&out)[0]["params"]["prompt"][0]["text"], "replacement");
}

#[test]
fn stop_during_open_reports_init_without_an_account_read() {
    let mut driver = crate::driver::protocol(SessionAgent::Vibe, &start());
    assert!(say(driver.as_mut(), "first prompt").is_empty());
    let opening = request(&begin(driver.as_mut(), true), "session/new");
    let stopped = driver.say(Say::Interrupt { request: "stop".into() });
    assert!(
        stopped
            .iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert!(!stopped.iter().any(|out| matches!(out, Out::Init { .. })));
    let mut state = config("ask", "fake", "off", &["off"]);
    state["sessionId"] = json!(SESSION);
    let out = reply(driver.as_mut(), &opening, state);
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Init { native_id, .. } if native_id == SESSION))
    );
    assert!(methods(&out).is_empty());
    assert_eq!(methods(&say(driver.as_mut(), "replacement")), ["_account/read"]);
}

#[test]
fn stop_during_opening_settings_delivers_init_and_rechecks_the_replacement() {
    let start = Start {
        model: Some("fake2"),
        ..start()
    };
    let mut driver = crate::driver::protocol(SessionAgent::Vibe, &start);
    assert!(say(driver.as_mut(), "stopped prompt").is_empty());
    let opening = request(&begin(driver.as_mut(), true), "session/new");
    let mut state = config("ask", "fake", "off", &["off"]);
    state["sessionId"] = json!(SESSION);
    let out = reply(driver.as_mut(), &opening, state);
    assert_eq!(methods(&out), ["session/set_config_option"]);
    assert!(!out.iter().any(|out| matches!(out, Out::Init { .. })));
    let setting = request(&out, "session/set_config_option");

    assert_eq!(
        driver.say(Say::Interrupt { request: "stop".into() }),
        [Out::ProtocolWake]
    );
    assert!(matches!(
        say(driver.as_mut(), "replacement").as_slice(),
        [Out::TurnQueued(_)]
    ));
    let stopped = driver.quiet();
    assert!(stopped.windows(2).any(|pair| matches!(
        pair,
        [Out::Init { native_id, .. }, Out::Result { interrupted: true, .. }] if native_id == SESSION
    )));
    assert_eq!(methods(&stopped), ["session/cancel"]);

    let out = reply(driver.as_mut(), &setting, config("ask", "fake2", "off", &["off"]));
    assert_eq!(methods(&out), ["_account/read"]);
    let account = request(&out, "_account/read");
    let out = reply(driver.as_mut(), &account, json!({"plan": {"kind": "chat"}}));
    assert_eq!(methods(&out), ["session/prompt"]);
    assert_eq!(sent(&out)[0]["params"]["prompt"][0]["text"], "replacement");
}
