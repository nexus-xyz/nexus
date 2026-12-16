use super::*;

fn inbox_carrier(id: i64) -> WbEvent {
    WbEvent::User {
        text: "linked message".into(),
        images: vec![],
        from: Some(crate::event::Sender::Session {
            thread_id: "sender".into(),
            title: "Sender".into(),
        }),
        inbox_ids: vec![id],
    }
}

#[tokio::test]
async fn a_stale_inbox_carrier_cannot_restore_a_message_already_read() {
    use crate::event::InboxStatus;
    use crate::linked::inbox::InboxAdmission;

    let (workbench, _) = fixture();
    workbench
        .change("t", |record| record.summary.orchestration = true)
        .expect("enable inbox reads");
    let id = queue_inbox_message(&workbench);
    let mut admission = InboxAdmission::begin(&workbench, "t").expect("admit original carrier");
    let seq = admission.log(inbox_carrier(id)).expect("log carrier").seq;
    workbench
        .restore_inbox_prompt("t", seq)
        .expect("restore original carrier");
    assert_eq!(
        workbench
            .read_inbox("t", None)
            .expect("read restored message")
            .message_ids,
        [id]
    );

    drop(admission);
    let row = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(row.state, InboxStatus::Delivered);
    assert_eq!(row.delivered_seq, None);
    assert_eq!(
        workbench
            .events("t", 0)
            .expect("events")
            .iter()
            .filter(|stored| stored.event == WbEvent::QueueCancel { seq })
            .count(),
        1
    );
}

#[tokio::test]
async fn shutdown_waits_for_an_inbox_carrier_without_a_registered_run() {
    use crate::linked::inbox::{InboxAdmission, QUIT};

    let (workbench, live) = fixture();
    workbench.finish("t", &live, (0, None), Instant::now()).await;
    let id = queue_inbox_message(&workbench);
    let mut admission = InboxAdmission::begin(&workbench, "t").expect("admit inbox delivery");
    let seq = admission.log(inbox_carrier(id)).expect("log carrier").seq;
    let shutdown = workbench.shutdown();
    tokio::pin!(shutdown);
    assert!(futures::poll!(&mut shutdown).is_pending());
    assert_eq!(
        workbench
            .start(
                workbench.record("t").expect("session"),
                user_input("linked message"),
                seq,
                StartTurn::Linked,
                0,
                None,
            )
            .await
            .expect_err("shutdown must refuse a new launch"),
        QUIT
    );
    drop(admission);
    shutdown.await;
    assert!(workbench.live("t").is_none());
    let row = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(row.state, crate::event::InboxStatus::Pending);
    assert_eq!(row.delivered_seq, None);
}

#[tokio::test]
async fn a_retry_that_cannot_launch_restores_the_inbox_carrier() {
    let (workbench, live, _hold, id, seq) = checkpoint_held_inbox().await;
    let say = user_input("linked message");
    {
        let mut state = live.state();
        state.initialized = false;
        state.checkpoint = None;
        state.resend = crate::resume_recovery::Resend::keep(
            crate::event::SessionAgent::Claude,
            true,
            Some(say),
            seq,
            StartTurn::Linked,
        );
    }
    workbench.send_lined_up("t", &live).expect("send opening prompt");
    assert!(live.state().unsent.is_empty());
    live.mark_reaped();

    workbench.finish("t", &live, (1, None), Instant::now()).await;

    let row = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(row.state, crate::event::InboxStatus::Pending);
    assert_eq!(row.delivered_seq, None);
    assert!(workbench.events("t", 0).expect("events").into_iter().any(
        |stored| matches!(stored.event, WbEvent::Error { text, .. } if text == "test host refused a fresh launch")
    ));
}

#[tokio::test]
async fn a_turn_log_failure_does_not_restore_a_dispatched_carrier() {
    let temp = tempfile::tempdir().expect("test directory");
    let path = temp.path().join("inbox.sqlite");
    let (workbench, live) = fixture_with(Store::open(&path).expect("store"), Arc::new(Quiet::default()));
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    rusqlite::Connection::open(&path)
        .expect("test connection")
        .execute_batch(
            "CREATE TRIGGER fail_turn_start BEFORE INSERT ON events
             WHEN json_extract(NEW.body, '$.kind') = 'turnStart'
             BEGIN SELECT RAISE(ABORT, 'test turn log failure'); END;",
        )
        .expect("reject the TurnStart write");
    let id = queue_inbox_message(&workbench);

    assert_eq!(workbench.pump_inbox("t").await.expect("pump inbox"), [id]);

    let row = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(row.state, crate::event::InboxStatus::Delivered);
    assert!(row.delivered_seq.is_some());
    assert!(
        live.state()
            .turns
            .front()
            .is_some_and(|turn| turn.phase == crate::TurnPhase::Active)
    );
    assert!(live.state().unsent.is_empty());
    assert!(
        !workbench
            .events("t", 0)
            .expect("events")
            .into_iter()
            .any(|stored| matches!(stored.event, WbEvent::TurnStart { .. }))
    );
}

#[tokio::test]
async fn reaped_cleanup_keeps_newer_settings() {
    use crate::{Change, Effort, ThreadPatch};

    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.said = 3;
        state
            .changes
            .insert("model".into(), (1, Change::Model(Some("old".into()))));
        state
            .changes
            .insert("effort".into(), (2, Change::Effort(Some(Effort::Low))));
        state.changes.insert("fast".into(), (3, Change::Fast(true)));
    }
    live.mark_reaped();
    workbench
        .update(
            "t",
            ThreadPatch {
                model: Some(Some("new".into())),
                effort: Some(None),
                fast: Some(false),
                ..Default::default()
            },
        )
        .expect("save settings for the next run");

    workbench.finish("t", &live, (0, None), Instant::now()).await;

    let saved = workbench.record("t").expect("session").summary;
    assert_eq!(
        (saved.model.as_deref(), saved.effort, saved.fast),
        (Some("new"), None, false)
    );
}

#[tokio::test]
async fn launch_failure_counts_only_person_steers_as_unread() {
    let host = Arc::new(Quiet::default());
    let (workbench, live) = fixture_with(Store::in_memory().expect("store"), host.clone());
    workbench.finish("t", &live, (0, None), Instant::now()).await;
    let inner = Arc::downgrade(&workbench.inner);
    *host.before_failed_launch.lock().expect("launch hook") = Some(Box::new(move |request| {
        let workbench = Workbench {
            inner: inner.upgrade().expect("workbench"),
        };
        let live = workbench.live(&request.thread_id).expect("registered launch");
        let mut state = live.state();
        state.steering.insert(2, crate::SteerSource::Linked);
        state.steering.insert(3, crate::SteerSource::Person);
    }));
    assert!(
        !workbench
            .start(
                workbench.record("t").expect("session"),
                user_input("linked message"),
                1,
                StartTurn::Linked,
                0,
                None,
            )
            .await
            .expect("test host rejected launch")
    );

    let notices: Vec<_> = workbench
        .events("t", 0)
        .expect("events")
        .into_iter()
        .filter_map(|stored| match stored.event {
            WbEvent::Notice { text } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(
        notices,
        ["The agent could not start, so it did not read your last message. Send it again to continue."]
    );
}

#[tokio::test]
async fn a_connection_refresh_leaves_the_reaped_runs_observations_intact() {
    let (workbench, live) = fixture();
    let connection = {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
        state.connection.mcp = Some(vec![]);
        state.connection.mcp_unavailable = Some("last observation".into());
        state.connection.clone()
    };
    live.mark_reaped();

    assert!(workbench.connection("t").await.is_err());
    assert_eq!(live.state().connection, connection);
}

#[test]
fn a_reaped_run_does_not_publish_late_connection_observations() {
    let (workbench, live) = fixture();
    live.state().connection.model = Some("late observation".into());
    live.mark_reaped();

    workbench
        .publish_connection("t", &live)
        .expect("ignore the observation");

    assert!(workbench.events("t", 0).expect("events").is_empty());
}

#[tokio::test]
async fn cancelling_an_update_cannot_reopen_admission_after_quit() {
    use crate::linked::inbox::InboxAdmission;

    let (workbench, live) = fixture();
    workbench.finish("t", &live, (0, None), Instant::now()).await;
    workbench.reserve_update_restart().expect("reserve update");

    workbench.shutdown().await;
    workbench.shutdown_for_update().await;
    workbench.cancel_update_restart();

    assert!(InboxAdmission::begin(&workbench, "t").is_err());
    assert!(
        workbench
            .start(
                workbench.record("t").expect("session"),
                user_input("late linked message"),
                1,
                StartTurn::Linked,
                0,
                None,
            )
            .await
            .is_err()
    );
}
