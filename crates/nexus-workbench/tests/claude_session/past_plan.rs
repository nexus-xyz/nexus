//! A plan that is used up, on an account whose maker goes on with paid credits. The agent is a stand-in.

use super::plan_then_key::{limited, press, said, settled};
use super::*;

fn waits_until(resets: i64) -> Option<LimitStop> {
    Some(LimitStop {
        resets_at: Some(resets),
        scheduled: true,
        credits: true,
    })
}

/// The first report of paid use stops the turn. What the person writes meanwhile reaches no agent, also after a restart
/// of Nexus, and goes at the reset behind the turn that was cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paid_credits_stop_the_session_until_the_reset() {
    let s = setup("creditswait");
    let (id, resets) = limited(&s, "paidcredits slow", None).await;
    let stopped = wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    assert_eq!(stopped.limited, waits_until(resets));

    s.workbench.send(&id, "and the links too").await.expect("send");
    settled(&s.workbench, &id).await;
    s.workbench.shutdown().await;
    let workbench = open(&s.host, &s.db);
    workbench.send(&id, "and the pictures").await.expect("send");
    settled(&workbench, &id).await;
    let events = workbench.events(&id, 0).expect("events");
    assert_eq!(turn_ends(&events), [TurnStatus::Error]);
    assert_eq!(s.host.launches.lock().expect("launches").len(), 1);
    assert_eq!(thread(&workbench, &id).limited, waits_until(resets));

    workbench.continue_at_resets(resets + 60_000).await;
    let events = wait_for(&workbench, &id, |e| turn_ends(e).len() == 4).await;
    assert_eq!(turn_ends(&events)[1..], [TurnStatus::Completed; 3]);
    assert_eq!((continues(&events), said(&events, "usage credits")), (1, 0));
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Nexus dies after it saved the stop and before the turn ended. The next start does not take the turn up, because the
/// credits would pay. The reset does, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crash_while_the_turn_is_stopped_goes_on_at_the_reset() {
    let s = setup("creditscrash");
    let (id, resets) = limited(&s, "slow", None).await;
    wait_for(&s.workbench, &id, |e| {
        e.iter().any(|e| matches!(e.event, WbEvent::TurnStart { .. }))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    // The store as it is at that moment, with the stop in it.
    let died = s.root.join("died.sqlite3");
    let store = rusqlite::Connection::open(&s.db).expect("store");
    store
        .execute("vacuum into ?1", [died.to_string_lossy()])
        .expect("a copy");
    s.workbench.shutdown().await;
    let stop = serde_json::to_string(&waits_until(resets)).expect("the stop");
    let store = rusqlite::Connection::open(&died).expect("the copy");
    let saved = "update threads set limit_stop = ?2 where id = ?1";
    assert_eq!(store.execute(saved, [&id, &stop]).expect("the stop"), 1);
    drop(store);

    let config = Config {
        scope: "gw|org".into(),
        resume_cut_turns: true,
        shell: nexus_workbench::process::Shell::sh(),
        transcripts: Some(s.root.join("transcripts")),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::open(&died).expect("store"), s.host.clone(), config).expect("start again");
    settled(&workbench, &id).await;
    let events = workbench.events(&id, 0).expect("events");
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted]);
    assert_eq!((said(&events, "resuming"), continues(&events)), (0, 0));
    assert_eq!(thread(&workbench, &id).limited, waits_until(resets));

    workbench.continue_at_resets(resets + 60_000).await;
    let events = wait_for(&workbench, &id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(turn_ends(&events)[1], TurnStatus::Completed);
    assert_eq!(continues(&events), 1);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The person presses: the session goes on with the credits, in that session, until the plan resets. Then it stops at
/// the next report again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_lets_the_credits_pay_until_the_reset() {
    let s = setup("creditspay");
    let (id, resets) = limited(&s, "paidcredits slow", None).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "planCredits").await.expect("the press");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(turn_ends(&events)[1], TurnStatus::Completed);
    assert_eq!(said(&events, "On Claude usage credits until your plan resets"), 1);
    s.workbench.send(&id, "paidcredits").await.expect("send");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    settled(&s.workbench, &id).await;
    assert_eq!(turn_ends(&events)[2], TurnStatus::Completed);
    assert_eq!(thread(&s.workbench, &id).limited, None);

    let store = rusqlite::Connection::open(&s.db).expect("store");
    let passed = "update plan_back set body = json_set(body, '$.resetsAt', 1) where thread_id = ?1";
    assert_eq!(store.execute(passed, [&id]).expect("the press"), 1);
    s.workbench.send(&id, "paidcredits slow").await.expect("send");
    let stopped = wait_stopped(&s.workbench, &id, 4).await;
    assert_eq!(stopped.limited, waits_until(resets));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The report comes with the turn's last call. The turn is done, so at the reset only what the person wrote goes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_turn_that_was_done_is_not_continued() {
    let s = setup("creditsdone");
    let (id, resets) = limited(&s, "paidcredits", None).await;
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 1).await;
    settled(&s.workbench, &id).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Completed]);
    assert_eq!(thread(&s.workbench, &id).limited, waits_until(resets));
    s.workbench.send(&id, "hello").await.expect("send");
    settled(&s.workbench, &id).await;
    s.workbench.continue_at_resets(resets + 60_000).await;
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    settled(&s.workbench, &id).await;
    assert_eq!((turn_ends(&events).len(), continues(&events)), (2, 0));
    assert_eq!(thread(&s.workbench, &id).limited, None);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
