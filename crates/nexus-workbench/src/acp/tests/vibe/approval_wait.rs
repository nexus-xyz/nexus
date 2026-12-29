use std::time::Duration;

use super::*;

/// Vibe waits for the person's approval with no limit in its ask and accept-edits modes. Its 60 second MCP limit starts
/// only when it sends `tools/call`, after the approval. So an Allow given minutes later still reaches Vibe.
#[tokio::test(start_paused = true)]
async fn a_slow_approval_still_reaches_vibe() {
    let mut driver = Driver::new(&start(), vibe::profile());
    open(&mut driver);
    prompt(&mut driver);
    update(
        &mut driver,
        json!({"sessionUpdate":"tool_call","toolCallId":"one","kind":"other","title":"terminal_run",
               "rawInput":{"command":"touch done"},"_meta":{"tool_name":"mcp_nexus_app.terminal_run"}}),
    );
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0","id":"ask-1","method":"session/request_permission",
            "params":{"sessionId":SESSION,"toolCall":{"toolCallId":"one"},"options":[
                {"optionId":"yes","kind":"allow_once","name":"Allow"},
                {"optionId":"no","kind":"reject_once","name":"Deny"}]}
        })
        .to_string(),
    );
    let request_id = out
        .iter()
        .find_map(|out| match out {
            Out::Event(WbEvent::Approval { request_id, .. }) => Some(request_id.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no approval: {out:?}"));

    tokio::time::advance(Duration::from_secs(5 * 60)).await;
    let idle = driver.quiet();
    assert!(
        !idle.contains(&Out::Cancelled {
            request_id: request_id.clone()
        }),
        "{idle:?}"
    );

    let out = driver.say(Say::Allow {
        request_id,
        input: json!({}),
        answers: None,
        remember: None,
    });
    let answer = sent(&out)
        .into_iter()
        .find(|line| line["id"] == "ask-1")
        .unwrap_or_else(|| panic!("no answer: {out:?}"));
    assert_eq!(
        answer["result"]["outcome"],
        json!({"outcome":"selected","optionId":"yes"})
    );
}
