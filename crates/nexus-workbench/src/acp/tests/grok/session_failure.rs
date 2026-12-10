use super::*;

fn bind_error(session_id: &str) -> String {
    format!("workspace session not found: {session_id} — call bind_local_session() first")
}

fn opened_driver() -> Driver {
    let (mut driver, open) = open(Default, false);
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
    driver
}

fn active_turn() -> (Driver, Value) {
    let mut driver = opened_driver();
    let out = driver.prompt("Read the file".into(), vec![]);
    assert_eq!(methods(&out), ["session/prompt"]);
    (driver, sent(&out)[0]["id"].clone())
}

fn failed_tool(driver: &mut Driver, call: &str, message: &str) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": SESSION,
                "update": {
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": call,
                    "title": "read_file",
                    "status": "failed",
                    "rawOutput": {"error": "tool_execution_failed", "message": message},
                },
            },
        })
        .to_string(),
    )
}

fn answer_cancelled(driver: &mut Driver, prompt: &Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc": "2.0", "id": prompt, "result": {"stopReason": "cancelled"}}).to_string())
}

fn assert_failed_with(out: &[Out], notice: &str) {
    assert!(
        out.iter().any(|entry| matches!(
            entry,
            Out::Result { error: Some(error), interrupted: false, .. } if error == notice
        )),
        "{out:?}"
    );
}

#[test]
fn grok_bind_error_cancels_the_turn_and_notices_once() {
    let (mut driver, prompt) = active_turn();
    let temp = std::env::temp_dir().join(format!("wb-grok-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&temp).expect("create the test temporary directory");
    driver.agent_temp_dir(temp.clone());

    let error = bind_error(SESSION);
    let first = failed_tool(&mut driver, "first", &error);
    let first_notices = notices(&first);
    assert_eq!(first_notices.len(), 1, "{first:?}");
    assert!(first_notices[0].contains(&temp.display().to_string()));
    #[cfg(unix)]
    assert!(
        first_notices[0]
            .lines()
            .nth(1)
            .is_some_and(|reading| reading.ends_with(" free")),
        "{first_notices:?}"
    );
    assert_eq!(methods(&first), ["session/cancel"]);
    assert_eq!(sent(&first)[0]["params"]["sessionId"], SESSION);

    let second = failed_tool(&mut driver, "second", &error);
    assert!(notices(&second).is_empty(), "{second:?}");
    assert!(sent(&second).is_empty(), "{second:?}");

    let queued = driver.say(Say::User {
        text: "Try again".into(),
        images: vec![],
    });
    assert_eq!(queued, [Out::TurnQueued { person: true }]);
    let finished = answer_cancelled(&mut driver, &prompt);
    assert_failed_with(&finished, &first_notices[0]);
    assert_eq!(methods(&finished), ["session/prompt"]);
    let next_prompt = &sent(&finished)[0];
    assert_eq!(next_prompt["params"]["prompt"][0]["text"], "Try again");

    let next = failed_tool(&mut driver, "third", &error);
    std::fs::remove_dir(&temp).expect("remove the test temporary directory");
    let next_notices = notices(&next);
    assert_eq!(next_notices.len(), 1, "{next:?}");
    assert_eq!(methods(&next), ["session/cancel"]);
    assert_failed_with(&answer_cancelled(&mut driver, &next_prompt["id"]), &next_notices[0]);
}

#[test]
fn grok_bind_error_fails_an_agent_initiated_turn_when_it_goes_quiet() {
    let mut driver = opened_driver();
    let out = failed_tool(&mut driver, "first", &bind_error(SESSION));
    assert_eq!(methods(&out), ["session/cancel"]);
    let notices = notices(&out);
    assert_eq!(notices.len(), 1, "{out:?}");
    assert_failed_with(&driver.quiet(), &notices[0]);
}

#[test]
fn grok_ordinary_tool_error_keeps_the_turn_running() {
    let (mut driver, _) = active_turn();
    for (call, message) in [
        ("first", "File not found".to_string()),
        ("second", bind_error("a-different-session")),
    ] {
        let out = failed_tool(&mut driver, call, &message);
        assert!(notices(&out).is_empty(), "{out:?}");
        assert!(sent(&out).is_empty(), "{out:?}");
    }
}
