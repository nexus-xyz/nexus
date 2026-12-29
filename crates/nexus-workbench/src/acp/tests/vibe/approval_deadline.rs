use std::time::Duration;

use super::*;

/// The agent asks to run a Nexus tool. Returns the approval's request id.
fn ask(driver: &mut Driver, call: &str, rpc: &str) -> String {
    update(
        driver,
        json!({"sessionUpdate":"tool_call","toolCallId":call,"kind":"other","title":"terminal_run",
               "rawInput":{"command":"touch done"},"_meta":{"tool_name":"mcp_nexus_app.terminal_run"}}),
    );
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0","id":rpc,"method":"session/request_permission",
            "params":{"sessionId":SESSION,"toolCall":{"toolCallId":call},"options":[
                {"optionId":"yes","kind":"allow_once","name":"Allow"},
                {"optionId":"no","kind":"reject_once","name":"Deny"}]}
        })
        .to_string(),
    );
    out.iter()
        .find_map(|out| match out {
            Out::Event(WbEvent::Approval { request_id, .. }) => Some(request_id.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no approval: {out:?}"))
}

fn allow(driver: &mut Driver, request_id: &str) -> Vec<Out> {
    driver.say(Say::Allow {
        request_id: request_id.into(),
        input: json!({}),
        answers: None,
        remember: None,
    })
}

/// The outcomes Nexus sent back to the agent's permission requests, as (rpc id, outcome, option).
fn answers(out: &[Out]) -> Vec<(Value, Value, Value)> {
    sent(out)
        .into_iter()
        .filter(|line| line.get("result").is_some())
        .map(|line| {
            let outcome = &line["result"]["outcome"];
            (
                line["id"].clone(),
                outcome["outcome"].clone(),
                outcome["optionId"].clone(),
            )
        })
        .collect()
}

fn asking(profile: Profile) -> Driver {
    let mut driver = Driver::new(&start(), profile);
    open(&mut driver);
    prompt(&mut driver);
    driver
}

#[tokio::test(start_paused = true)]
async fn a_late_approval_after_the_agent_gave_up_runs_nothing() {
    for deadline in [vibe::profile().approval_deadline, None] {
        let mut driver = asking(Profile {
            approval_deadline: deadline,
            ..vibe::profile()
        });
        let request_id = ask(&mut driver, "one", "ask-1");
        tokio::time::advance(Duration::from_secs(60)).await;
        let now = tokio::time::Instant::now();
        let due = driver.wake_at(now).is_some_and(|at| at <= now);
        let expired = driver.quiet();
        let late = allow(&mut driver, &request_id);
        if deadline.is_some() {
            assert!(due, "the deadline wakes the driver");
            assert!(expired.contains(&Out::Cancelled {
                request_id: request_id.clone()
            }));
            assert_eq!(answers(&expired), [(json!("ask-1"), json!("cancelled"), Value::Null)]);
            assert!(late.is_empty(), "{late:?}");
        } else {
            assert!(!due && expired.is_empty(), "{expired:?}");
            assert_eq!(answers(&late), [(json!("ask-1"), json!("selected"), json!("yes"))]);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_repeated_call_after_the_deadline_runs_once() {
    let mut driver = asking(vibe::profile());
    let first = ask(&mut driver, "one", "ask-1");
    tokio::time::advance(Duration::from_secs(60)).await;
    driver.quiet();
    let second = ask(&mut driver, "two", "ask-2");
    let mut out = allow(&mut driver, &first);
    out.extend(allow(&mut driver, &second));
    assert_eq!(answers(&out), [(json!("ask-2"), json!("selected"), json!("yes"))]);
}
