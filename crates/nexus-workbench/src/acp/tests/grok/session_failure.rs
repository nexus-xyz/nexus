use super::*;

const BIND_ERROR: &str =
    "workspace session not found: 00000000-0000-0000-0000-000000000000 — call bind_local_session() first";

fn active_turn() -> (Driver, Value) {
    let (mut driver, open) = open(Default, false);
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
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

#[test]
fn grok_bind_error_cancels_the_turn_and_notices_once() {
    let (mut driver, prompt) = active_turn();
    let missing = std::env::current_dir()
        .expect("test working directory")
        .join("grok-tmp");
    driver.agent_temp_dir(missing.clone());

    let first = failed_tool(&mut driver, "first", BIND_ERROR);
    let first_notices = notices(&first);
    assert_eq!(first_notices.len(), 1, "{first:?}");
    assert!(first_notices[0].contains(&missing.display().to_string()));
    assert_eq!(methods(&first), ["session/cancel"]);
    assert_eq!(sent(&first)[0]["params"]["sessionId"], SESSION);

    let second = failed_tool(&mut driver, "second", BIND_ERROR);
    assert!(notices(&second).is_empty(), "{second:?}");
    assert!(sent(&second).is_empty(), "{second:?}");

    let finished =
        driver.read(&json!({"jsonrpc": "2.0", "id": prompt, "result": {"stopReason": "cancelled"}}).to_string());
    assert!(
        finished
            .iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert_eq!(methods(&driver.prompt("Try again".into(), vec![])), ["session/prompt"]);
    let next = failed_tool(&mut driver, "third", BIND_ERROR);
    assert_eq!(notices(&next).len(), 1, "{next:?}");
    assert_eq!(methods(&next), ["session/cancel"]);
}

#[test]
fn grok_ordinary_tool_error_keeps_the_turn_running() {
    let (mut driver, _) = active_turn();
    let out = failed_tool(&mut driver, "first", "File not found");
    assert!(notices(&out).is_empty(), "{out:?}");
    assert!(sent(&out).is_empty(), "{out:?}");
}
