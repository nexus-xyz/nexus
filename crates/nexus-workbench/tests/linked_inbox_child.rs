//! `message_child` through the inbox when a write fails or the inbox refuses: a steer's row and its message's delivery
//! are one write, and an archived child stays archived when its message is refused.
mod support;
use nexus_workbench::event::{SessionAgent, WbEvent};
use nexus_workbench::{MessageStatus, OrchCode, ThreadPatch};
use rusqlite::{Connection, params};
use support::*;

fn database(s: &Setup) -> Connection {
    Connection::open(s.root.join("workbench.sqlite3")).expect("the workbench's database")
}

/// The second write of a steer fails: the message's change to `delivered`. Nothing names the message then: a restart
/// must not find a row that carries it while it still waits, or the pump delivers it twice.
#[tokio::test]
async fn a_steer_whose_delivery_fails_writes_no_row_that_names_its_message() {
    let s = setup("inbox-steer-atomic", bounded());
    let lead = root(&s, new_root(&s.project, "Lead")).await.id;
    let worker = s
        .workbench
        .start_child(&lead, child(SessionAgent::Claude, "slow nostep hold Build it"))
        .await
        .expect("start the worker")
        .id;
    wait_for(&s.workbench, &worker, |events| {
        events.iter().any(|row| matches!(row.event, WbEvent::Read { .. })) && turn_ends(events).is_empty()
    })
    .await;
    let db = database(&s);
    db.execute_batch(
        "create trigger fail_delivery before update of state on inbox when new.state = 'delivered' \
         begin select raise(abort, 'the disk went away'); end;",
    )
    .expect("the failing write");

    let sent = s
        .workbench
        .message_child(&lead, &worker, "Check the build")
        .await
        .expect("the message waits in the inbox");
    assert_ne!(sent.status, MessageStatus::Steered);
    let id = sent.message_id.expect("an inbox id");
    let events = s.workbench.events(&worker, 0).expect("events");
    let carriers: Vec<i64> = events
        .iter()
        .filter(|row| matches!(&row.event, WbEvent::User { inbox_ids, .. } if inbox_ids.contains(&id)))
        .map(|row| row.seq)
        .collect();
    assert!(carriers.is_empty(), "rows {carriers:?} name a message that still waits");
    let state: String = db
        .query_row("select state from inbox where id = ?1", [id], |row| row.get(0))
        .expect("the message");
    assert_eq!(state, "pending");
    db.execute_batch("drop trigger fail_delivery;")
        .expect("the disk is back");
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A message to an archived idle child brings it back. When the inbox refuses the message, the child stays archived.
#[tokio::test]
async fn a_refused_message_leaves_an_archived_child_archived() {
    let s = setup("inbox-archived-refused", bounded());
    let lead = root(&s, new_root(&s.project, "Lead")).await.id;
    let worker = finished_child(&s, &lead, child(SessionAgent::Claude, "Build it"))
        .await
        .id;
    s.workbench
        .update(
            &worker,
            ThreadPatch {
                archived: Some(true),
                ..ThreadPatch::default()
            },
        )
        .expect("archive the worker");
    // The worker's inbox is full of the lead's messages: more than one sender, and one session, may leave.
    let db = database(&s);
    for n in 0..100 {
        db.execute(
            "insert into inbox (thread_id, sender_id, sender_title, relation, body, state, created_at, expires_at, \
             counted) values (?1, ?2, 'Lead', 'parent', ?3, 'pending', ?4, ?5, 1)",
            params![worker, lead, format!("Waiting {n}"), n, i64::MAX],
        )
        .expect("a waiting message");
    }

    let refused = s
        .workbench
        .message_child(&lead, &worker, "Wake up")
        .await
        .expect_err("the inbox is full");
    assert_eq!(refused.code, OrchCode::InboxFull, "{}", refused.message);
    assert!(
        thread(&s.workbench, &worker).archived,
        "a refused message brought it back"
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}
