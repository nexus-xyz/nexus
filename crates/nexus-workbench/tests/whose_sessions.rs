//! Two people of one organization share a computer, one after the other: each has their own sessions there.

use nexus_workbench::event::SessionAgent;
use nexus_workbench::{HandOff, Workbench};

use crate::support::*;
use crate::work_owner::{Shared, runs_end, schedule};

/// A session of who is signed in, whose first turn ended.
async fn made(shared: &Shared, workbench: &Workbench, text: &str) -> String {
    let id = workbench
        .create_thread(new_root(&shared.s.project, text))
        .await
        .expect("session")
        .id;
    wait_for(workbench, &id, |events| turn_ends(events).len() == 1).await;
    id
}

fn shown(workbench: &Workbench) -> Vec<String> {
    let mut ids: Vec<String> = workbench
        .threads()
        .expect("sessions")
        .into_iter()
        .map(|session| session.id)
        .collect();
    ids.sort();
    ids
}

fn found(workbench: &Workbench, word: &str) -> usize {
    workbench.search(word, 10).expect("search").len()
}

#[tokio::test]
async fn each_person_has_their_own_sessions() {
    let shared = Shared::new("whose-sessions").await;
    let ada = shared.start("ada_1").await;
    let source = made(&shared, &ada, "Marmalade").await;
    let fork = ada.fork_thread(&source, None).await.expect("a fork").id;
    let side = ada.side_chat(&source).await.expect("a side chat").id;
    let kept = ada
        .save_schedule(None, schedule(&shared, "Triage"), None)
        .expect("saved")
        .schedule;
    ada.run_schedules(kept.next_run_at.expect("a time")).await;
    runs_end(&ada, &[&kept.id]).await;
    let run = ada
        .schedule_view_of(&kept.id)
        .expect("schedule")
        .schedule
        .runs
        .remove(0);
    let old = made(&shared, &ada, "Notes").await;
    let hand_off = HandOff {
        agent: SessionAgent::Claude,
        prompt: "Finish the notes.".into(),
        title: None,
        model: None,
        effort: None,
    };
    let next = ada.hand_off(&old, hand_off).await.expect("a handoff").id;
    wait_for(&ada, &next, |events| turn_ends(events).len() == 1).await;
    let adas = [source.clone(), fork, side, run.thread_id.expect("a session"), old, next];
    for id in &adas {
        assert!(ada.holds_session(id).expect("reads"));
    }
    let list = shown(&ada);
    assert_ne!(found(&ada, "Marmalade"), 0);
    ada.shutdown().await;

    let bea = shared.start("bea_1").await;
    assert_eq!(shown(&bea), Vec::<String>::new());
    assert_eq!(found(&bea, "Marmalade"), 0);
    for id in &adas {
        assert!(!bea.holds_session(id).expect("reads"));
        assert!(bea.has_session(id).expect("reads"), "it stays on the computer");
    }
    let beas = made(&shared, &bea, "Liquorice").await;
    // Bea's agent reaches none of Ada's sessions, in the same words as one that never was.
    let to = async |id: &str| {
        let refused = bea.message_session(&beas, id, "Hello").await.expect_err("refused");
        refused.to_string().replace(id, "it")
    };
    assert_eq!(to(&source).await, to("t_never").await);
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    assert_eq!(shown(&ada), list);
    for id in &adas {
        assert!(ada.holds_session(id).expect("reads"));
    }
    assert!(!ada.holds_session(&beas).expect("reads"));
    ada.shutdown().await;
}
