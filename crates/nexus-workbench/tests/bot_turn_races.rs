//! The crash and race cases of a session Gateway owns: what Gateway may rely on when a host stops or a call comes late.

use std::time::Duration;

use serde_json::json;

use crate::bot_turns::{Setup, mark, marks, of_kind, send, wait_for};
use crate::turn_token::{TOOL, relay, token_for};

/// A send that answered has its receipt already: another connection reads the input's marked row (the receipt is
/// written in the same transaction), and a host started again on the store still knows the input.
#[tokio::test]
async fn an_accepted_input_has_its_receipt_before_the_answer() {
    let (s, workbench) = Setup::new("accepted-receipt");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow", false, "m_1").await.expect("send");
    // No wait: the answer came, so the row and its receipt are in the store now.
    assert!(marks(&s.rows(&id)).contains(&mark("user", "m_1", None, None)));
    let status = workbench.input_status(&id, "m_1", false).expect("status");
    assert_ne!(status["state"], "unknown");
    workbench.shutdown().await;
    drop(workbench);

    let workbench = s.open(false);
    let status = workbench.input_status(&id, "m_1", false).expect("status");
    assert_ne!(status["state"], "unknown", "{status}");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Gateway's Stop for an input the host has not admitted yet cancels it for good: after a host restart too, the input
/// that arrives late is refused and never runs.
#[tokio::test]
async fn a_stop_before_the_input_arrives_holds_after_a_restart() {
    let (s, workbench) = Setup::new("stop-first");
    let id = s.owned(&workbench).await;
    let stopped = workbench.interrupt_input(&id, "m_late").expect("stop");
    assert_eq!(stopped, "not_started");
    workbench.shutdown().await;
    drop(workbench);

    let workbench = s.open(false);
    let late = send(&workbench, &id, "Hi", false, "m_late").await;
    assert!(late.is_err_and(|error| error.starts_with("cancelled:")));
    let status = workbench.input_status(&id, "m_late", false).expect("status");
    assert_eq!(status["state"], "cancelled");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !marks(&s.rows(&id))
            .iter()
            .any(|(kind, input, ..)| kind.as_str() == "user" && *input == "m_late")
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A tool call the agent opened in a turn that has ended gets no token when it reaches the host late: the turn's
/// grant ends with the turn.
#[tokio::test]
async fn a_late_call_from_an_ended_turn_gets_no_token() {
    let (s, workbench) = Setup::new("late-call");
    let id = s.owned(&workbench).await;
    workbench.set_turn_token(&id, "m_1", "tok-1").expect("token");
    send(&workbench, &id, "relay", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    relay(&s, &format!("OPEN {TOOL} {}", json!({ "note": 4 }))).await;
    relay(&s, "END").await;
    wait_for(&s, &id, |rows| of_kind(rows, "turnEnd").len() == 2).await;

    assert_eq!(token_for(&workbench, &id, 4).await, None);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
