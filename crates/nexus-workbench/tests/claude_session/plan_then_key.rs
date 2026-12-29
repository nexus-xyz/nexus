//! A plan at its usage limit, in an organization with a provider key of its own. The agent and Gateway are stand-ins.

use super::*;
use nexus_workbench::session_commands::Refusal;

const BUDGET: &str = r#"API Error: 402 {"error":{"message":"The organization's budget is used up."}}"#;

/// A session on the person's plan whose limit resets in an hour. Returns the reset, in milliseconds.
pub(super) async fn limited(s: &Setup, text: &str, model: Option<&str>) -> (String, i64) {
    let resets = nexus_workbench::now_ms() / 1000 + 3600;
    let resets_at = ("FAKE_CLAUDE_RESETS_AT".into(), resets.to_string());
    s.host.extra.lock().expect("extra").extend([resets_at]);
    let id = s
        .workbench
        .create_thread(NewThread {
            name: None,
            via: Via::Subscription,
            provider: None,
            model: model.map(String::from),
            ..new_thread(&s.project, text)
        })
        .await
        .expect("create")
        .id;
    (id, resets * 1000)
}

fn payers(s: &Setup) -> Vec<Via> {
    s.host
        .launches
        .lock()
        .expect("launches")
        .iter()
        .map(|launch| launch.via)
        .collect()
}

pub(super) fn said(events: &[StoredEvent], words: &str) -> usize {
    notices(events).iter().filter(|text| text.contains(words)).count()
}

/// The press on "Continue on Acme's API key", or back on the plan, as the app sends it.
pub(super) async fn press(s: &Setup, id: &str, via: &str) -> Result<(), Refusal> {
    let args = serde_json::json!({ "session": id, "via": via, "idempotencyKey": "k" });
    let api = crate::api::api_for(s.workbench.clone(), s.root.clone());
    api.configure_session(serde_json::from_value(args).expect("the call"))
        .await
}

fn waits_until(resets: i64) -> Option<LimitStop> {
    Some(LimitStop {
        resets_at: Some(resets),
        scheduled: true,
        credits: false,
    })
}

pub(super) async fn settled(workbench: &Workbench, id: &str) {
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(thread(workbench, id).status != nexus_workbench::event::ThreadStatus::Running);
}

/// The organization has a key, and nobody pressed. The session waits, and what is written meanwhile goes to the plan. At
/// the reset the plan takes it on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_used_up_plan_waits_although_there_is_a_key() {
    let s = setup("keywaits");
    s.host.own_key.store(true, Ordering::SeqCst);
    let (id, resets) = limited(&s, "hitlimit", None).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    s.workbench
        .send(&id, "hitlimit, and the links too")
        .await
        .expect("send");
    let stopped = wait_stopped(&s.workbench, &id, 2).await;
    settled(&s.workbench, &id).await;
    assert_eq!((stopped.via, stopped.limited), (Via::Subscription, waits_until(resets)));

    s.workbench.continue_at_resets(resets + 60_000).await;
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert_eq!(turn_ends(&events)[2], TurnStatus::Completed);
    assert_eq!((continues(&events), said(&events, "organization's key")), (1, 0));
    assert!(
        payers(&s).iter().all(|via| *via == Via::Subscription),
        "{:?}",
        payers(&s)
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The limit falls in the middle of a turn that wrote a file already, and the person presses. The same agent goes on with
/// the same conversation and model on the key, once. The plan pays again at the first message after the reset, and at its
/// next limit the session stops again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_goes_on_with_the_key_until_the_reset() {
    let s = setup("keygoeson");
    s.host.own_key.store(true, Ordering::SeqCst);
    let (id, resets) = limited(&s, "write hitlimit", None).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "nexus").await.expect("the press");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Error, TurnStatus::Completed]);
    assert_eq!(
        (
            continues(&events),
            said(&events, "On your organization's key until your plan resets")
        ),
        (1, 1)
    );
    assert_eq!(payers(&s), [Via::Subscription, Via::Nexus]);
    let on_key = thread(&s.workbench, &id);
    assert_eq!((on_key.via, on_key.limited), (Via::Nexus, None));
    {
        let launches = s.host.launches.lock().expect("launches");
        // The model that ran is named, so the key's default cannot stand in for it.
        assert!(launches[1].model.is_some());
        assert!(
            launches[1].args.iter().any(|arg| arg.contains("resume")),
            "{:?}",
            launches[1].args
        );
    }

    // Before the reset the key pays, in the same run. A second press changes nothing.
    press(&s, &id, "nexus").await.expect("again");
    s.workbench.send(&id, "hello").await.expect("send");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert_eq!(payers(&s).len(), 2);

    // An hour later.
    let store = rusqlite::Connection::open(&s.db).expect("store");
    let passed = "update plan_back set body = json_set(body, '$.resetsAt', 1) where thread_id = ?1";
    assert_eq!(store.execute(passed, [&id]).expect("the way back"), 1);
    s.workbench.send(&id, "hello again").await.expect("send");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 4).await;
    assert_eq!(payers(&s), [Via::Subscription, Via::Nexus, Via::Subscription]);
    assert_eq!(said(&events, "Back on your Claude plan."), 1);
    let back = thread(&s.workbench, &id);
    // The default model is the default again.
    assert_eq!((back.via, back.model), (Via::Subscription, None));

    s.workbench.send(&id, "hitlimit").await.expect("send");
    let stopped = wait_stopped(&s.workbench, &id, 5).await;
    settled(&s.workbench, &id).await;
    assert_eq!((stopped.via, stopped.limited), (Via::Subscription, waits_until(resets)));
    assert_eq!(payers(&s).len(), 3);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The person can pick the key before the limit, and go back to the plan before the reset.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_payer_changes_in_the_middle_of_a_session_and_back() {
    let s = setup("keyandback");
    s.host.own_key.store(true, Ordering::SeqCst);
    let (id, _) = limited(&s, "hello", None).await;
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 1).await;
    press(&s, &id, "nexus").await.expect("the key");
    settled(&s.workbench, &id).await;
    // Nothing waited, so nothing is sent for the person.
    assert_eq!(payers(&s), [Via::Subscription]);
    s.workbench.send(&id, "hello").await.expect("send");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    press(&s, &id, "subscription").await.expect("the plan");
    s.workbench.send(&id, "hello").await.expect("send");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert_eq!(payers(&s), [Via::Subscription, Via::Nexus, Via::Subscription]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The budget refuses the key's turn: the session waits for the reset as it does without a key, and tries nothing more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_budget_that_refuses_leaves_the_session_waiting_for_the_reset() {
    let s = setup("keybudget");
    s.host.own_key.store(true, Ordering::SeqCst);
    *s.host.key_refusal.lock().expect("refusal") = Some(BUDGET.into());
    let (id, resets) = limited(&s, "hitlimit", Some("claude-opus-5-6")).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "nexus").await.expect("the press");
    let events = wait_for(&s.workbench, &id, |e| said(e, "Waiting for your Claude plan") == 1).await;
    settled(&s.workbench, &id).await;
    let waits = thread(&s.workbench, &id);
    assert_eq!(
        (waits.via, waits.model.as_deref()),
        (Via::Subscription, Some("claude-opus-5-6"))
    );
    assert_eq!(waits.limited, waits_until(resets));
    assert_eq!(turn_ends(&events), [TurnStatus::Error; 2]);
    let refusal = |e: &StoredEvent| matches!(&e.event, WbEvent::TurnEnd { error: Some(error), .. } if error.contains("budget is used up"));
    assert_eq!(events.iter().filter(|e| refusal(e)).count(), 1);
    assert_eq!(payers(&s), [Via::Subscription, Via::Nexus]);

    // At the reset the plan takes it on.
    s.workbench.continue_at_resets(resets + 60_000).await;
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert_eq!(turn_ends(&events)[2], TurnStatus::Completed);
    assert_eq!(payers(&s)[2], Via::Subscription);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// No key: the press is refused, the session waits, and nothing starts on another payer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_key_the_session_waits_for_the_reset() {
    let s = setup("keynone");
    let (id, resets) = limited(&s, "hitlimit", None).await;
    let stopped = wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    let refused = press(&s, &id, "nexus").await;
    assert!(matches!(refused, Err(Refusal::Argument("via", _))), "{refused:?}");
    assert_eq!(stopped.limited, waits_until(resets));
    assert_eq!(payers(&s), [Via::Subscription]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
