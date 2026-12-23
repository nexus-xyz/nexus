//! What a cloud machine tells Gateway of its sessions (`relay/facts.rs`), beside the rows that it sends its own clients.

use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::conformance_tests::on_a_still_clock;
use super::row_facts_tests::{at_rest, command};
use crate::relay::facts::tell;
use crate::secrets::UploadSecrets;

async fn told(frames: &mut mpsc::Receiver<String>) -> Value {
    let frame = tokio::time::timeout(std::time::Duration::from_secs(20), frames.recv());
    let frame = frame.await.expect("a frame in time").expect("a frame");
    let frame: Value = serde_json::from_str(&frame).expect("JSON");
    assert_eq!(frame["type"], "sessionFacts");
    assert_eq!(frame["sessions"].as_array().map(Vec::len), Some(1), "{frame}");
    frame["sessions"][0].clone()
}

#[test]
fn gateway_hears_every_fact_once_then_what_changed_and_no_secret() {
    on_a_still_clock(async {
        let reset = "2999-01-01T00:00:00Z";
        let mut host = at_rest(json!({
            "limited": {"resetsAt": reset, "scheduled": true},
            "handoffFrom": {"session": "b", "title": "Use hunter2-hunter2", "agent": "codex"},
        }))
        .await;
        let root = tempfile::tempdir().expect("a folder");
        let secrets = UploadSecrets::for_test(root.path());
        secrets.values.remember(["hunter2-hunter2"]);
        let (frames, mut said) = mpsc::channel(1);
        let (workbench, moves) = (host.server.api.workbench().clone(), host.server.hub.moves());
        nexus_task::spawn(async move { tell(workbench, secrets, moves, &frames).await });

        let all = told(&mut said).await;
        assert_eq!(all["threadId"], "a");
        assert_eq!(all["limited"]["scheduled"], true, "{all}");
        assert!(all["limited"]["at"].is_i64() && all["limited"]["resetsAt"].is_i64());
        assert_eq!(all["handoffFrom"]["title"], "Use [redacted]");
        for none in ["background", "wake", "effort"] {
            assert_eq!(all.get(none), Some(&Value::Null), "{none} is said to be none");
        }
        assert!(all.get("settled").is_none());
        // The host continues by itself, so Gateway must not.
        assert!(all["limited"].get("leftToGateway").is_none());

        // A pin is no fact that the machine tells, so no frame is for it.
        command(&mut host, "updateSession", "k-1", json!({"pinned": true})).await;
        command(&mut host, "updateSession", "k-2", json!({"continueAtReset": false})).await;
        assert_eq!(told(&mut said).await["limited"]["scheduled"], false);
        command(&mut host, "updateSession", "k-3", json!({"settled": true})).await;
        let settled = told(&mut said).await;
        assert_eq!(settled["settled"]["is"], true, "{settled}");
        assert!(settled["settled"]["at"].is_i64());
    });
}
