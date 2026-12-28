//! The end of an account on a computer whose service runs on (`src/signed_out.rs`), with the stand-in `claude`.

use crate::support;

use std::time::Duration;

use nexus_workbench::event::{NoticeKind, SessionAgent, StoredEvent, TurnStatus, Via, WbEvent};
use nexus_workbench::signed_out::{AccountStop, LIMIT};
use nexus_workbench::{Halt, NewThread};
use support::*;

const LOCAL: &str = "|";

/// A wait that never ends fails its test, and does not hold the others.
async fn within(test: impl Future<Output = ()>) {
    let limit = Duration::from_secs(50);
    tokio::time::timeout(limit, test).await.expect("it takes too long");
}

fn at_work(events: &[StoredEvent]) -> bool {
    events.iter().any(|e| matches!(e.event, WbEvent::TurnStart { .. }))
}

fn signed_out(events: &[StoredEvent]) -> bool {
    events
        .iter()
        .any(|e| e.event.notice_kind() == Some(NoticeKind::SignedOut))
}

/// The agent's pid and the pid of the process it started in a session of its own.
async fn pids(s: &Setup) -> Vec<i32> {
    let file = s.root.join("repo/keepchild.pids");
    let read = || -> Vec<i32> {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        text.split_whitespace().filter_map(|pid| pid.parse().ok()).collect()
    };
    until("the agent's own process", || read().len() == 2).await;
    read()
}

fn runs(pid: i32) -> bool {
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
}

#[tokio::test]
async fn an_accounts_agents_end_with_what_they_left_running_and_a_local_one_goes_on() {
    within(async {
        let s = setup("signed-out", bounded());
        s.workbench.set_scope(LOCAL);
        let local = NewThread {
            via: Via::Subscription,
            ..new_root(&s.project, "slow")
        };
        let local = s.workbench.create_thread(local).await.expect("a local session").id;
        s.wait_for_event(&local, at_work).await;
        s.workbench.set_scope("gw|org");
        let mine = new_root(&s.project, "keepchild session slow");
        let mine = s.workbench.create_thread(mine).await.expect("a session").id;
        let pids = pids(&s).await;
        s.wait_for_event(&mine, at_work).await;

        let stop = AccountStop::begin(&s.workbench, LIMIT).await;
        assert_eq!(stop.still_running(), [] as [String; 0]);
        assert!(!pids.iter().any(|pid| runs(*pid)), "{pids:?}");
        let events = s.workbench.events(&mine, 0).expect("its log");
        assert_eq!(turn_ends(&events), [TurnStatus::Interrupted]);
        assert!(signed_out(&events));
        assert_eq!(s.workbench.halt(&mine), Ok(Some(Halt::Person)));
        assert!(s.workbench.is_live(&local));
        let events = s.workbench.events(&local, 0).expect("its log");
        assert!(turn_ends(&events).is_empty() && !signed_out(&events), "{events:?}");

        // The host has not changed the account yet.
        let early = s.workbench.send(&mine, "hello").await;
        assert!(early.is_err_and(|error| error.contains("signing out")));
        drop(stop);
        s.workbench.send(&mine, "hello again").await.expect("sent");
        s.wait_for_event(&mine, |e| turn_ends(e).last() == Some(&TurnStatus::Completed))
            .await;
        s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&s.root);
    })
    .await;
}

#[tokio::test]
async fn an_agent_that_starts_does_not_start_and_its_message_stays() {
    within(async {
        let s = setup("signed-out-starting", bounded());
        let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
        *s.host.launch_gate.lock().expect("gate") = Some(gate.clone());
        let new = new_root(&s.project, "keepchild slow");
        let workbench = s.workbench.clone();
        // It answers after the launch, which waits for the gate.
        let starting = nexus_task::spawn(async move { workbench.create_thread(new).await });
        let launches = || s.host.launches.lock().expect("launches").clone();
        until("the launch", || launches().len() == 1).await;
        let id = launches()[0].thread_id.clone();
        let workbench = s.workbench.clone();
        let stop = nexus_task::spawn(async move { AccountStop::begin(&workbench, LIMIT).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        gate.add_permits(1);
        let stop = stop.await.expect("stopped");
        let _ = starting.await.expect("it answers");
        assert_eq!(stop.still_running(), [] as [String; 0]);
        assert!(!s.workbench.is_live(&id));
        assert!(signed_out(&s.workbench.events(&id, 0).expect("its log")));
        assert!(!s.root.join("repo/keepchild.pids").exists(), "no agent ran");
        let _ = std::fs::remove_dir_all(&s.root);
    })
    .await;
}

/// The person stops a start that waits for their sign-in: it ends at once, as a stopped one, not at the wait's limit.
#[tokio::test]
async fn a_stopped_start_waits_for_no_sign_in() {
    within(async {
        let s = setup("stopped-sign-in", bounded());
        s.host.nobody_signs_in.store(true, std::sync::atomic::Ordering::SeqCst);
        let new = new_root(&s.project, "keepchild slow");
        let workbench = s.workbench.clone();
        let starting = nexus_task::spawn(async move { workbench.create_thread(new).await });
        let launches = || s.host.launches.lock().expect("launches").clone();
        until("the launch", || launches().len() == 1).await;
        let id = launches()[0].thread_id.clone();
        s.workbench.stop(&id).expect("stopped");
        let _ = starting.await.expect("it answers");
        assert!(!s.workbench.is_live(&id));
        assert!(!s.root.join("repo/keepchild.pids").exists(), "no agent ran");
        let _ = std::fs::remove_dir_all(&s.root);
    })
    .await;
}

#[tokio::test]
async fn a_session_that_waits_for_the_result_of_one_that_stopped_does_not_go_on() {
    within(async {
        let s = setup("signed-out-crew", bounded());
        let lead = root_at_work(&s, new_root(&s.project, "relay Plan the release")).await;
        let child = start(&s, &lead.id, SessionAgent::Claude, "Builder", "slow Build it").await;
        s.wait_for_event(&child.id, at_work).await;
        end_relay(&s, &lead.id).await;
        let launches = launches_of(&s, &lead.id).len();
        drop(AccountStop::begin(&s.workbench, LIMIT).await);
        assert_eq!(s.workbench.halt(&lead.id), Ok(Some(Halt::Person)));
        until("the result", || has_result(&s.workbench, &lead.id, &child.id)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!s.workbench.is_live(&lead.id));
        assert_eq!(launches_of(&s, &lead.id).len(), launches);
        let _ = std::fs::remove_dir_all(&s.root);
    })
    .await;
}

/// With no time to end in, the agent is named. Nexus goes on until it ended.
#[tokio::test]
async fn an_agent_that_does_not_end_in_time_is_named() {
    within(async {
        let s = setup("signed-out-late", bounded());
        let new = new_root(&s.project, "keepchild session slow");
        let id = s.workbench.create_thread(new).await.expect("a session").id;
        let pids = pids(&s).await;
        let stop = AccountStop::begin(&s.workbench, Duration::ZERO).await;
        assert_eq!(stop.still_running(), std::slice::from_ref(&id));
        drop(stop);
        until("its end", || !s.workbench.is_live(&id)).await;
        assert!(!pids.iter().any(|pid| runs(*pid)), "{pids:?}");
        let _ = std::fs::remove_dir_all(&s.root);
    })
    .await;
}
