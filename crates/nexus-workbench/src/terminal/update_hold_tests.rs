//! What an update of the host waits for in the shared terminal, besides a command that runs. These start real shells.

use std::time::{Duration, Instant};

use serde_json::json;

use super::pager_tests::{THREAD, workbench};
use crate::Workbench;
use crate::lease::{Claim, Reserve, Work};

fn waits_for(wb: &Workbench) -> Vec<Claim> {
    wb.lease().holding(Reserve::Update).cloned().collect()
}

/// A new host reads such a command as cancelled. A sleep loses nothing of it.
#[tokio::test]
async fn an_update_waits_for_a_command_that_the_person_has_yet_to_answer() {
    let wb = workbench("default");
    let args = json!({"command": "make deploy", "request_id": "one"});
    let asked = wb.terminal(THREAD, "run", args, false).await.expect("staged");
    assert_eq!(asked["status"], "awaitingUser");
    let refused = wb.reserve(Reserve::Update).expect_err("the update would cancel it");
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: a command waits for your answer."
    );
    let claims = waits_for(&wb);
    assert_eq!(claims.len(), 1, "{claims:?}");
    let claim = &claims[0];
    assert_eq!((claim.thread.as_str(), claim.title.as_str()), (THREAD, "make deploy"));
    assert_eq!(claim.terminal.as_deref(), asked["id"].as_str());
    assert!(!wb.lease().held(), "a sleep does not wait for it");
    assert!(wb.lease().awake_holds().is_empty());

    let decline = json!({"id": asked["id"]});
    wb.terminal(THREAD, "decline", decline, true).await.expect("declined");
    assert_eq!(waits_for(&wb), []);
    assert!(wb.reserve(Reserve::Update).is_ok());
}

/// Waits until the update waits for a shell, or for none.
#[cfg(unix)]
async fn shell(wb: &Workbench, works: bool) {
    let started = Instant::now();
    while waits_for(wb).iter().any(|claim| claim.work == Work::Shell) != works {
        assert!(started.elapsed() < Duration::from_secs(10), "it never became {works}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn an_update_waits_for_a_program_in_a_shared_shell_and_not_for_the_shell() {
    let wb = workbench("default");
    let args = json!({"request_id": "one"});
    let opened = wb.terminal(THREAD, "open", args, true).await.expect("a shell");
    let id = &opened["id"];
    let types = |data: &str| wb.terminal(THREAD, "input", json!({"id": id, "data": data}), true);
    // The shell answers, so it is at its prompt.
    types("echo ready-$((1+1))\n").await.expect("typed");
    let started = Instant::now();
    loop {
        let read = wb
            .terminal(THREAD, "read", json!({"id": id}), true)
            .await
            .expect("read");
        if read["output"].as_str().is_some_and(|text| text.contains("ready-2")) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "{read}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    shell(&wb, false).await;

    types("sleep 300\n").await.expect("typed");
    shell(&wb, true).await;
    let claims = waits_for(&wb);
    assert_eq!(claims.len(), 1, "{claims:?}");
    assert_eq!((claims[0].thread.as_str(), claims[0].title.as_str()), (THREAD, ""));
    assert_eq!(claims[0].terminal.as_deref(), id.as_str());
    assert!(!wb.lease().held(), "a sleep does not wait for it, as before");

    types("\u{3}").await.expect("typed");
    shell(&wb, false).await;
    wb.terminal(THREAD, "stop", json!({"id": id}), true)
        .await
        .expect("stopped");
}
