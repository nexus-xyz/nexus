//! A plan at its usage limit, in an organization with no provider key: the person lets Nexus's own agent go on.

use super::plan_then_key::{limited, press, settled};
use super::*;

fn runs(s: &Setup) -> Vec<(SessionAgent, Via)> {
    let launches = s.host.launches.lock().expect("launches");
    launches.iter().map(|launch| (launch.agent, launch.via)).collect()
}

fn switches(events: &[StoredEvent], words: &str) -> usize {
    events
        .iter()
        .filter(|e| matches!(&e.event, WbEvent::AgentSwitched { text, .. } if text.contains(words)))
        .count()
}

const CLAUDE: (SessionAgent, Via) = (SessionAgent::Claude, Via::Subscription);
const NEXUS: (SessionAgent, Via) = (SessionAgent::Nexus, Via::Nexus);

/// Nexus goes on once, on the same model, and keeps the session until the reset. Then Claude Code goes on in the
/// conversation it left, on the plan. At the next limit the session stops again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_lets_nexus_go_on_until_the_reset() {
    let s = setup("nexusgoeson");
    let (id, resets) = limited(&s, "write hitlimit", Some("claude-opus-5-6")).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    let native = |s: &Setup| {
        Store::open(&s.db)
            .expect("store")
            .thread(&id)
            .expect("row")
            .expect("row")
            .native_id
    };
    let claudes = native(&s);
    press(&s, &id, "nexusAgent").await.expect("the press");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Error, TurnStatus::Completed]);
    assert_eq!(
        (
            continues(&events),
            switches(&events, "on credits until your Claude plan resets")
        ),
        (1, 1)
    );
    let on = thread(&s.workbench, &id);
    assert_eq!((on.agent, on.via, on.limited), (NEXUS.0, NEXUS.1, None));
    assert_eq!(on.model.as_deref(), Some("nexus/claude-opus-5-6"));

    // Before the reset Nexus keeps it, in the same run. A second press changes nothing.
    press(&s, &id, "nexusAgent").await.expect("again");
    s.workbench.send(&id, "hello").await.expect("send");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert_eq!(runs(&s), [CLAUDE, NEXUS]);

    // An hour later, two messages at once.
    let store = rusqlite::Connection::open(&s.db).expect("store");
    let passed = "update plan_back set body = json_set(body, '$.resetsAt', 1) where thread_id = ?1";
    assert_eq!(store.execute(passed, [&id]).expect("the way back"), 1);
    let (one, two) = tokio::join!(
        s.workbench.send(&id, "hello again"),
        s.workbench.send(&id, "and hello again")
    );
    one.and(two).expect("send");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() >= 4).await;
    settled(&s.workbench, &id).await;
    assert_eq!(runs(&s), [CLAUDE, NEXUS, CLAUDE]);
    assert_eq!(switches(&events, "Your Claude plan pays again"), 1);
    let back = thread(&s.workbench, &id);
    assert_eq!((back.agent, back.via), CLAUDE);
    assert_eq!(back.model.as_deref(), Some("claude-opus-5-6"));
    {
        let launches = s.host.launches.lock().expect("launches");
        assert!(launches[2].args.contains(&claudes), "{:?}", launches[2].args);
    }

    let turns = turn_ends(&s.workbench.events(&id, 0).expect("events")).len();
    s.workbench.send(&id, "hitlimit").await.expect("send");
    let stopped = wait_stopped(&s.workbench, &id, turns + 1).await;
    settled(&s.workbench, &id).await;
    assert_eq!((stopped.agent, stopped.via), CLAUDE);
    assert_eq!(stopped.limited.and_then(|stop| stop.resets_at), Some(resets));
    assert_eq!(runs(&s).len(), 3);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The credits do not pay either: the session waits for the plan's reset as before the press, and tries nothing more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn credits_that_refuse_leave_the_session_waiting_for_the_reset() {
    let s = setup("nexusrefused");
    *s.host.key_refusal.lock().expect("refusal") = Some("Your monthly limit is spent.".into());
    let (id, resets) = limited(&s, "hitlimit", None).await;
    wait_stopped(&s.workbench, &id, 1).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "nexusAgent").await.expect("the press");
    wait_for(&s.workbench, &id, |e| switches(e, "waits for your Claude plan") == 1).await;
    settled(&s.workbench, &id).await;
    let waits = thread(&s.workbench, &id);
    assert_eq!((waits.agent, waits.via), CLAUDE);
    let stop = LimitStop {
        resets_at: Some(resets),
        scheduled: true,
        credits: false,
    };
    assert_eq!(waits.limited, Some(stop));
    assert_eq!(runs(&s), [CLAUDE, NEXUS]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Only a session that waits can be taken over, and the person can go back to the plan before the reset.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nexus_takes_only_a_session_that_waits_and_gives_it_back_on_a_press() {
    let s = setup("nexusgivesback");
    let (id, _) = limited(&s, "hello", None).await;
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 1).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "nexusAgent").await.expect_err("nothing waits");
    s.workbench.send(&id, "hitlimit").await.expect("send");
    wait_stopped(&s.workbench, &id, 2).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "nexusAgent").await.expect("the press");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    settled(&s.workbench, &id).await;
    press(&s, &id, "subscription").await.expect("the plan");
    s.workbench.send(&id, "hello").await.expect("send");
    wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 4).await;
    assert_eq!(runs(&s), [CLAUDE, NEXUS, CLAUDE]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
