//! Gateway's Stop for one input, and its fence, in a session Gateway owns (`nexus_workbench::turn_control`).

use std::time::Duration;

use nexus_workbench::Workbench;
use serde_json::{Value, json};

use crate::bot_turns::{Setup, ends, mark, marks, of_kind, send, wait_for};

fn stop(workbench: &Workbench, id: &str, message: &str) -> &'static str {
    workbench.interrupt_input(id, message).unwrap_or_else(|e| panic!("{e}"))
}

fn status(workbench: &Workbench, id: &str, message: &str) -> Value {
    workbench
        .input_status(id, message, false)
        .unwrap_or_else(|e| panic!("{e}"))
}

/// A Stop names its input: a waiting one never starts, the running one stops and the input behind it runs as its
/// own turn, untouched; an unknown one is cancelled for good; an ended one says so.
#[tokio::test]
async fn a_stop_for_one_input_leaves_the_other_turns_alone() {
    let (s, workbench) = Setup::new("stop-one");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    send(&workbench, &id, "slow", false, "m_2").await.expect("send");
    send(&workbench, &id, "Go on", false, "m_3").await.expect("send");

    assert_eq!(stop(&workbench, &id, "m_3"), "not_started");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(status(&workbench, &id, "m_1")["state"], "accepted", "m_1 runs on");
    assert_eq!(status(&workbench, &id, "m_3")["state"], "cancelled");
    let late = send(&workbench, &id, "Go on", false, "m_3").await;
    assert!(late.is_err_and(|e| e.starts_with("cancelled:")));

    assert_eq!(stop(&workbench, &id, "m_1"), "interrupted");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rows = s.rows(&id);
    let turns: Vec<_> = marks(&rows).into_iter().filter(|(kind, ..)| kind != "user").collect();
    assert_eq!(
        turns,
        [
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_3", Some(false), Some("interrupted")),
            mark("turnEnd", "m_1", Some(false), None),
            mark("turnStart", "m_2", None, None),
        ],
        "m_2 runs as its own turn, and nothing stops it"
    );
    assert_eq!(stop(&workbench, &id, "m_1"), "ended");

    assert_eq!(stop(&workbench, &id, "m_never"), "not_started");
    let never = send(&workbench, &id, "Hi", false, "m_never").await;
    assert!(never.is_err_and(|e| e.starts_with("cancelled:")));

    assert_eq!(stop(&workbench, &id, "m_2"), "interrupted");
    wait_for(&s, &id, |rows| ends(rows).len() == 4).await;
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A fence stops the running turn, cancels the waiting inputs, and refuses every later send, after a restart too.
#[tokio::test]
async fn a_fenced_session_takes_no_more_input() {
    let (s, workbench) = Setup::new("fence");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    send(&workbench, &id, "Go on", false, "m_2").await.expect("send");

    workbench.fence_thread(&id).expect("fenced");
    workbench.fence_thread(&id).expect("fenced again");
    wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    assert_eq!(status(&workbench, &id, "m_1")["status"], "interrupted");
    assert_eq!(
        status(&workbench, &id, "m_2"),
        json!({ "state": "cancelled", "reason": "fenced" })
    );
    let refused = send(&workbench, &id, "Hi", false, "m_3").await;
    assert!(refused.is_err_and(|e| e.starts_with("fenced:")));
    workbench.shutdown().await;
    drop(workbench);

    let workbench = s.open(true);
    let refused = send(&workbench, &id, "Hi", false, "m_4").await;
    assert!(refused.is_err_and(|e| e.starts_with("fenced:")));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        of_kind(&s.rows(&id), "turnStart").len(),
        2,
        "nothing ran after the fence"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Gateway stops the input of a turn that a restart cut, just as the turn is about to go on. The input has its last end,
/// so no turn of it starts.
#[tokio::test]
async fn a_stop_for_a_cut_input_holds_the_turn_that_would_go_on() {
    let (s, workbench) = Setup::new("stop-cut");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow subagent", false, "m_1")
        .await
        .expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown_machine().await;
    drop(workbench);

    let workbench = s.open(true);
    assert_eq!(stop(&workbench, &id, "m_1"), "interrupted");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rows = s.rows(&id);
    assert_eq!(of_kind(&rows, "turnStart").len(), 2, "{rows:#?}");
    assert_eq!(of_kind(&rows, "error").len(), 0, "{rows:#?}");
    assert_eq!(status(&workbench, &id, "m_1")["reason"], "interrupted");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
