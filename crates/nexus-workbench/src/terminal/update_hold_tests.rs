//! An update of the host waits for a program in a shared shell. These start real shells. `lease_tests.rs` has the
//! command that waits for the person.

use std::time::{Duration, Instant};

use serde_json::json;

use super::run_fixture::{THREAD, workbench};
use crate::Workbench;
use crate::lease::{Claim, Reserve, Work};

fn waits_for(wb: &Workbench) -> Vec<Claim> {
    wb.lease().holding(Reserve::Update).cloned().collect()
}

/// Waits until the update waits for a shell, or for none.
async fn shell(wb: &Workbench, works: bool) {
    let started = Instant::now();
    while waits_for(wb).iter().any(|claim| claim.work == Work::Shell) != works {
        assert!(started.elapsed() < Duration::from_secs(10), "it never became {works}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn an_update_waits_for_a_program_in_a_shared_shell_and_not_for_the_shell() {
    let wb = workbench("default");
    let args = json!({"request_id": "one"});
    let opened = wb.terminal(THREAD, "open", args, true).await.expect("a shell");
    let id = &opened["id"];
    let types = |data: &str| wb.terminal(THREAD, "input", json!({"id": id, "data": data}), true);
    let says = async |text: &str| {
        let started = Instant::now();
        loop {
            let read = wb
                .terminal(THREAD, "read", json!({"id": id}), true)
                .await
                .expect("read");
            if read["output"].as_str().is_some_and(|output| output.contains(text)) {
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "{read}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    // The shell answers, so it is at its prompt.
    types("echo ready-$((1+1))\n").await.expect("typed");
    says("ready-2").await;
    shell(&wb, false).await;

    // The program speaks once it has the terminal. A Ctrl+C before that goes to the shell, and the program stays.
    types("sh -c 'echo began-$((1+1)); exec sleep 300'\n")
        .await
        .expect("typed");
    says("began-2").await;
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
