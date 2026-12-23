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
                [Out::Event(WbEvent::Error { text, detail: None }), Out::Terminate]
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
        assert_eq!(methods(&out), ["session/prompt"]);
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
    assert!(
        stopped
            .iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert!(methods(&stopped).is_empty());
    let out = driver.quiet();
    assert_eq!(methods(&out), ["session/prompt"]);
    assert_eq!(sent(&out)[0]["params"]["prompt"][0]["text"], "replacement");
}
