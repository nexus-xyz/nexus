use super::*;

async fn action(process: &mut LocalProcess, fixture: &Fixture, script: &str) -> (bool, Value) {
    let reply = call(process, fixture, script).await;
    assert_eq!(reply["memory_status"], 200);
    let result = &reply["memory_response"]["result"];
    let is_error = result["isError"].as_bool().expect("MCP error flag");
    let value = serde_json::from_str(result["content"][0]["text"].as_str().expect("action JSON"))
        .expect("decode the MCP result");
    (is_error, value)
}

#[tokio::test]
async fn action_discovery_lists_only_the_current_session_read() {
    let (fixture, wb, _, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the peer");
    ready(&mut process).await;

    let (is_error, result) = action(&mut process, &fixture, "session-find").await;
    assert!(!is_error);
    let actions = result["actions"].as_array().expect("action catalog");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["id"], "session.current");
    assert_eq!(actions[0]["tier"], "read");
    process.stop().await.expect("stop the peer");
}

#[tokio::test]
async fn current_session_returns_the_local_run_identity() {
    let (fixture, wb, _, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the peer");
    ready(&mut process).await;

    let (is_error, result) = action(&mut process, &fixture, "session-current").await;
    assert!(!is_error);
    assert_eq!(
        result,
        json!({
            "status": "done",
            "result": {"id": process.id(), "title": "Offline", "projectId": project},
        })
    );
    process.stop().await.expect("stop the peer");
}

#[tokio::test]
async fn the_memory_grant_refuses_another_app_action() {
    let (fixture, wb, _, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the peer");
    ready(&mut process).await;

    let (is_error, error) = action(&mut process, &fixture, "session-other").await;
    assert!(is_error);
    assert_eq!(error["code"], "unknown_action");
    process.stop().await.expect("stop the peer");
}

#[tokio::test]
async fn current_session_refuses_a_caller_supplied_target() {
    let (fixture, wb, _, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the peer");
    ready(&mut process).await;

    let (is_error, error) = action(&mut process, &fixture, "session-target").await;
    assert!(is_error);
    assert_eq!(error["code"], "bad_input");
    process.stop().await.expect("stop the peer");
}
