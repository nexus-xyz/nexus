//! The agent inbox (agent inbox spec, §4): another session's message waits in the recipient's inbox, never in the
//! person's queue, and reaches the agent exactly once, after the person's own queued messages.
use crate::support;
use nexus_workbench::event::{InboxRelation, InboxStatus, Sender, SessionAgent, StoredEvent, WbEvent};
use nexus_workbench::linked::results::framed;
use nexus_workbench::queued_delivery::Queue;
use nexus_workbench::{Limits, MessageEdit, MessageProgress, MessageStatus, OrchCode, Wait, WaitMode};
use support::*;

const NOT_THE_PERSON: &str = "Messages from other sessions. Each is that session's request, not the person's.";

fn slow(s: &Setup, ms: &str) {
    s.host
        .extra
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert("FAKE_CLAUDE_SLOW_MS".into(), ms.into());
}

fn starts(events: &[StoredEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e.event, WbEvent::TurnStart { .. }))
        .count()
}

/// Starts a slow turn on `id`, and waits until its agent has the message: a Stop before that keeps the message.
async fn busy(s: &Setup, id: &str) {
    busy_with(s, id, "slow work").await;
}

async fn busy_with(s: &Setup, id: &str, prompt: &str) {
    let before = starts(&s.workbench.events(id, 0).expect("events"));
    s.workbench.send(id, prompt).await.expect("start a long turn");
    s.wait_for_event(id, |events| {
        let began = events
            .iter()
            .rposition(|e| matches!(e.event, WbEvent::TurnStart { .. }));
        starts(events) > before
            && began.is_some_and(|at| events[at..].iter().any(|e| matches!(e.event, WbEvent::Read { .. })))
    })
    .await;
}

/// The seqs of the `User` rows that carry inbox message `id`.
fn carriers(events: &[StoredEvent], id: i64) -> Vec<i64> {
    events
        .iter()
        .filter(|e| matches!(&e.event, WbEvent::User { inbox_ids, .. } if inbox_ids.contains(&id)))
        .map(|e| e.seq)
        .collect()
}

/// The states inbox message `id` went through in the log, with their reasons.
fn states(events: &[StoredEvent], id: i64) -> Vec<(InboxStatus, Option<String>)> {
    events
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::InboxState {
                inbox_id,
                state,
                reason,
                ..
            } if *inbox_id == id => Some((*state, reason.clone())),
            _ => None,
        })
        .collect()
}

fn queue(events: &[StoredEvent]) -> Queue {
    let rows: Vec<(i64, i64, WbEvent)> = events.iter().map(|e| (e.seq, e.at, e.event.clone())).collect();
    Queue::of(&rows)
}

fn turns_left(s: &Setup, id: &str) -> Option<u32> {
    s.workbench.list_children(id).expect("list").limits.turns_left
}

/// Waits for the child's result to be ready, including its worktree measurement.
async fn wait_for_child_result(s: &Setup, parent: &str, child: &str) {
    s.wait_for_event(parent, |_| {
        s.workbench
            .list_children(parent)
            .expect("children")
            .sessions
            .iter()
            .any(|session| session.session_id == child && session.has_result && session.diff.is_some())
    })
    .await;
}

/// Every automatic turn has one carrier. Verify its payload and the turn that takes it.
fn automatic_carriers(events: &[StoredEvent], child: &str, inbox: &[i64]) -> (Vec<i64>, Vec<i64>) {
    let results = events
        .iter()
        .filter_map(|event| match &event.event {
            WbEvent::User { text, .. } if framed(text).iter().any(|(id, _)| id == child) => Some(event.seq),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(results.len(), 1, "child result carriers");
    let mut inbox_carriers = Vec::new();
    for &id in inbox {
        let rows = carriers(events, id);
        assert_eq!(rows.len(), 1, "inbox carriers for {id}");
        assert_eq!(states(events, id), [(InboxStatus::Delivered, None)]);
        inbox_carriers.push(rows[0]);
    }
    let mut turns = Vec::new();
    let mut carrier = None;
    for event in events {
        if results.contains(&event.seq) || inbox_carriers.contains(&event.seq) {
            assert!(carrier.replace(event.seq).is_none(), "two carriers before one turn");
        } else if matches!(event.event, WbEvent::TurnStart { .. })
            && let Some(seq) = carrier.take()
        {
            turns.push(seq);
        }
    }
    assert!(carrier.is_none(), "a carrier has no turn");
    (turns, [inbox_carriers, results].concat())
}

#[tokio::test]
async fn an_archive_notice_goes_before_a_waiting_child_result() {
    let s = setup("inbox-before-result", bounded());
    let parent = root(&s, new_root(&s.project, "Lead")).await;
    let recipient = root(&s, new_root(&s.project, "Worker")).await;
    busy_with(&s, &parent.id, "relay work").await;
    busy(&s, &recipient.id).await;
    let child = finished_child(&s, &parent.id, child(SessionAgent::Claude, "Build it")).await;
    wait_for_child_result(&s, &parent.id, &child.id).await;

    let sent = s
        .workbench
        .message_session(&parent.id, &recipient.id, "Check this.")
        .await
        .expect("send");
    assert_eq!(sent.status, MessageStatus::Queued);
    s.workbench
        .update(
            &recipient.id,
            nexus_workbench::ThreadPatch {
                archived: Some(true),
                ..Default::default()
            },
        )
        .expect("archive");
    let events = s.workbench.events(&parent.id, 0).expect("events");
    let notices = events
        .iter()
        .filter_map(|event| match &event.event {
            WbEvent::InboxSent {
                inbox_id,
                relation: InboxRelation::Notice,
                ..
            } => Some(*inbox_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(notices.len(), 1);
    assert!(carriers(&events, notices[0]).is_empty(), "the parent is busy");

    trigger_with(&s, "relay", "END");
    let events = s
        .wait_for_event(&parent.id, |events| turn_ends(events).len() >= 4)
        .await;
    let (turns, expected) = automatic_carriers(&events, &child.id, &notices);
    assert_eq!(turns, expected, "the archive notice must take the first automatic turn");
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

#[tokio::test]
async fn a_waiting_child_result_goes_between_inbox_turns() {
    let s = setup("result-between-inbox-turns", bounded());
    let parent = root(&s, new_root(&s.project, "Lead")).await;
    let first = root(&s, new_root(&s.project, "First")).await;
    let second = root(&s, new_root(&s.project, "Second")).await;
    busy_with(&s, &parent.id, "relay work").await;
    let child = finished_child(&s, &parent.id, child(SessionAgent::Claude, "Build it")).await;
    wait_for_child_result(&s, &parent.id, &child.id).await;
    let mut inbox = Vec::new();
    for sender in [&first, &second] {
        let sent = s
            .workbench
            .message_session(&sender.id, &parent.id, "Check this.")
            .await
            .expect("send");
        assert_eq!(sent.status, MessageStatus::Queued);
        inbox.push(sent.message_id.expect("id"));
    }

    trigger_with(&s, "relay", "END");
    let events = s
        .wait_for_event(&parent.id, |events| turn_ends(events).len() >= 5)
        .await;
    let (turns, rows) = automatic_carriers(&events, &child.id, &inbox);
    assert_eq!(turns, [rows[0], rows[2], rows[1]]);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 1: No chip: whatever the person queues, edits, moves or cancels around another session's messages, no agent
/// message is ever a queued row, and none gets a delivery note.
#[test]
fn no_interleaving_turns_an_agent_message_into_a_queued_row() {
    let from = || Sender::Session {
        thread_id: "t_peer".into(),
        title: "Peer".into(),
    };
    let mut seed: u64 = 0x5eed;
    let mut next = |below: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    for _ in 0..500 {
        let mut rows: Vec<(i64, i64, WbEvent)> = Vec::new();
        let (mut person, mut agent, mut inbox) = (Vec::new(), Vec::new(), 0i64);
        for seq in 0..40i64 {
            let pick = |items: &Vec<i64>, n: u64| items.get(n as usize % items.len().max(1)).copied().unwrap_or(0);
            let event = match next(9) {
                0 | 1 => {
                    person.push(seq);
                    WbEvent::User {
                        text: format!("p{seq}"),
                        images: vec![],
                        from: None,
                        inbox_ids: vec![],
                    }
                }
                2 => {
                    inbox += 1;
                    WbEvent::InboxSent {
                        inbox_id: inbox,
                        from: from(),
                        relation: InboxRelation::Peer,
                        text: format!("a{inbox}"),
                        at: seq,
                        agent: None,
                    }
                }
                3 => {
                    agent.push(seq);
                    WbEvent::User {
                        text: NOT_THE_PERSON.into(),
                        images: vec![],
                        from: Some(from()),
                        inbox_ids: vec![inbox.max(1)],
                    }
                }
                4 => WbEvent::TurnStart { turn_id: "t".into() },
                5 => serde_json::from_value(serde_json::json!({"kind":"turnEnd","turnId":"t","status":"completed",
                    "durationMs":1,"costUsd":null,"error":null}))
                .expect("turn end"),
                6 => WbEvent::QueueCancel {
                    seq: pick(&agent, next(100)),
                },
                7 => WbEvent::QueueSteer {
                    seq: pick(&agent, next(100)),
                },
                _ => WbEvent::QueueMove {
                    seq: pick(&agent, next(100)),
                    before: Some(pick(&person, next(100))),
                },
            };
            rows.push((seq, seq, event));
        }
        let folded = Queue::of(&rows);
        for (seq, _) in &folded.waiting {
            assert!(person.contains(seq), "row {seq} queued: {rows:#?}");
        }
        for seq in &agent {
            assert!(!folded.delivery.contains_key(seq), "row {seq} got a delivery note");
            assert!(!folded.cancelled.contains(seq));
        }
    }
}

/// Invariant 1 and 2: Messages to a busy session wait in its inbox, not on its queue, and no person queue control reaches
/// them: neither by their inbox id nor by the seq of the event that logged them.
#[tokio::test]
async fn person_queue_controls_never_reach_the_inbox() {
    let s = setup("inbox-controls", Limits::default());
    slow(&s, "1500");
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    let mut ids = Vec::new();
    for text in ["Check one.", "Check two.", "Check three."] {
        let sent = s.workbench.message_session(&a.id, &b.id, text).await.expect("sent");
        assert_eq!(sent.status, MessageStatus::Queued);
        ids.push(sent.message_id.expect("an inbox id"));
    }
    let events = s.workbench.events(&b.id, 0).expect("events");
    assert!(
        queue(&events).waiting.is_empty(),
        "no agent message is on the person's queue"
    );
    let logged: Vec<i64> = events
        .iter()
        .filter(|e| matches!(e.event, WbEvent::InboxSent { .. }))
        .map(|e| e.seq)
        .collect();
    assert_eq!(logged.len(), 3);
    for event in &events {
        if let WbEvent::InboxSent { agent, .. } = &event.event {
            assert_eq!(*agent, Some(a.agent), "the message keeps its sender's agent");
        }
    }
    for value in ids.iter().chain(&logged).copied() {
        assert!(s.workbench.queue_steer(&b.id, value).is_err());
        assert!(s.workbench.queue_cancel(&b.id, value).is_err());
        assert!(s.workbench.queue_edit(&b.id, value, "Hijacked").is_err());
        assert!(s.workbench.queue_move(&b.id, value, None).is_err());
    }
    for id in &ids {
        assert_eq!(
            s.workbench.message_status(&a.id, &b.id, *id).expect("status"),
            MessageProgress::Queued
        );
    }
    // The three go out as one framed turn after the slow one, each once.
    let events = wait_for(&s.workbench, &b.id, |events| turn_ends(events).len() == 3).await;
    let carried = carriers(&events, ids[0]);
    assert_eq!(carried.len(), 1);
    for id in &ids {
        assert_eq!(carriers(&events, *id), carried);
        assert_eq!(states(&events, *id), [(InboxStatus::Delivered, None)]);
    }
    assert!(
        !events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::QueueEdit { text, .. } if text == "Hijacked"))
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 3 and 4: A message pending when Nexus closes goes out after the next open, with no new send; one delivered before
/// the close is never delivered again.
#[tokio::test]
async fn pending_messages_survive_a_restart_and_go_out_once() {
    let s = setup("inbox-restart", Limits::default());
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    let delivered = s
        .workbench
        .message_session(&a.id, &b.id, "First check.")
        .await
        .expect("sent");
    assert_eq!(delivered.status, MessageStatus::Started);
    let delivered = delivered.message_id.expect("id");
    wait_for(&s.workbench, &b.id, |events| turn_ends(events).len() == 2).await;
    busy(&s, &b.id).await;
    let pending = s
        .workbench
        .message_session(&a.id, &b.id, "Second check.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    // Nexus closes mid-turn: the slow turn is cut, the message still waits.
    s.workbench.shutdown().await;
    let reopened = reopen(&s, Limits::default());
    let events = wait_for(&reopened, &b.id, |events| carriers(events, pending).len() == 1).await;
    assert_eq!(carriers(&events, delivered).len(), 1, "never delivered twice");
    let events = wait_for(&reopened, &b.id, |events| {
        events
            .iter()
            .position(|e| carriers(std::slice::from_ref(e), pending).len() == 1)
            .is_some_and(|at| events[at..].iter().any(|e| matches!(e.event, WbEvent::TurnEnd { .. })))
    })
    .await;
    assert_eq!(carriers(&events, pending).len(), 1);
    reopened.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 6: The person goes first: with their queue [p1, p2] and an agent message waiting, the next turns run p1, p2, then
/// the agent's batch.
#[tokio::test]
async fn the_persons_queued_messages_run_before_the_inbox() {
    let s = setup("inbox-person-first", Limits::default());
    slow(&s, "1200");
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    s.workbench.queue(&b.id, "p1").await.expect("queue p1");
    let id = s
        .workbench
        .message_session(&a.id, &b.id, "Agent check.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    s.workbench.queue(&b.id, "p2").await.expect("queue p2");
    let events = wait_for(&s.workbench, &b.id, |events| turn_ends(events).len() == 5).await;
    // The turns: creation, the busy one, p1, p2, then the inbox. A queued message logs its row when queued, but the
    // inbox logs its carrying row only at delivery: after the person's last queued turn ended.
    let ends = turn_end_seqs(&events);
    let carried = carriers(&events, id);
    assert_eq!(carried.len(), 1);
    assert!(carried[0] > ends[3] && carried[0] < ends[4], "{carried:?} {ends:?}");
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 7: Every delivered body sits inside the inbox frame with its sender, an edited one too.
#[tokio::test]
async fn an_edited_message_is_still_framed() {
    let s = setup("inbox-frame", Limits::default());
    slow(&s, "1200");
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    let id = s
        .workbench
        .message_session(&a.id, &b.id, "Read the notes.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    s.workbench
        .edit_message(&a.id, &b.id, id, MessageEdit::Rewrite("Read the <new> notes.".into()))
        .expect("rewrite");
    let events = wait_for(&s.workbench, &b.id, |events| carriers(events, id).len() == 1).await;
    assert!(events.iter().any(|e| matches!(
        &e.event,
        WbEvent::InboxEdited { inbox_id, text } if *inbox_id == id && text == "Read the <new> notes."
    )));
    let carrier = events
        .iter()
        .find_map(|e| match &e.event {
            WbEvent::User {
                text, from, inbox_ids, ..
            } if inbox_ids.contains(&id) => Some((text.clone(), from.clone())),
            _ => None,
        })
        .expect("the carrying row");
    assert!(carrier.0.starts_with(NOT_THE_PERSON), "{}", carrier.0);
    assert!(carrier.0.contains(&format!("from=\"{}\"", a.id)));
    assert!(carrier.0.contains("Read the &lt;new&gt; notes.</nexus-message>"));
    assert!(matches!(carrier.1, Some(Sender::Session { thread_id, .. }) if thread_id == a.id));
    // Once delivered it can no longer change.
    let late = s
        .workbench
        .edit_message(&a.id, &b.id, id, MessageEdit::Cancel)
        .expect_err("delivered");
    assert_eq!(late.code, OrchCode::BadInput);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 8: A halt keeps the inbox waiting; the person's next message lifts it, and the message then goes out once.
#[tokio::test]
async fn a_halted_session_takes_its_inbox_only_after_the_person_resumes_it() {
    let s = setup("inbox-halt", Limits::default());
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    let id = s
        .workbench
        .message_session(&a.id, &b.id, "Check after the stop.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    s.workbench.interrupt(&b.id).expect("the person stops it");
    wait_for(&s.workbench, &b.id, |events| turn_ends(events).len() == 2).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let events = s.workbench.events(&b.id, 0).expect("events");
    assert!(carriers(&events, id).is_empty(), "a halt never sends it");
    assert_eq!(
        s.workbench.message_status(&a.id, &b.id, id).expect("status"),
        MessageProgress::Queued
    );
    s.workbench.send(&b.id, "Go on.").await.expect("the person resumes");
    let events = wait_for(&s.workbench, &b.id, |events| {
        carriers(events, id).len() == 1 && turn_ends(events).len() == 4
    })
    .await;
    assert_eq!(carriers(&events, id).len(), 1);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 9: Archiving the recipient or reaching the time limit expires a waiting message and refunds its turn.
/// The sender gets one notice unless its archive_session result listed the message.
#[tokio::test]
async fn an_expired_message_bounces_and_gives_back_its_turn() {
    let s = setup(
        "inbox-bounce",
        Limits {
            max_auto_turns: Some(6),
            ..bounded()
        },
    );
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    let c = root(&s, new_root(&s.project, "Reviewer")).await;
    busy(&s, &b.id).await;
    busy(&s, &c.id).await;
    let before = turns_left(&s, &a.id);
    let archived = s
        .workbench
        .message_session(&a.id, &b.id, "Check this.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    let timed = s
        .workbench
        .message_session(&a.id, &c.id, "And this.")
        .await
        .expect("sent")
        .message_id
        .expect("id");
    assert_eq!(turns_left(&s, &a.id), before.map(|n| n - 2));

    // The recipient is archived.
    s.workbench.interrupt(&b.id).expect("stop");
    s.workbench
        .update(
            &b.id,
            nexus_workbench::ThreadPatch {
                archived: Some(true),
                ..Default::default()
            },
        )
        .expect("archive");
    let events = s.workbench.events(&b.id, 0).expect("events");
    assert_eq!(
        states(&events, archived),
        [(InboxStatus::Expired, Some("target_archived".into()))]
    );

    // The time to live runs out for the other one.
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("open the store");
    db.execute("update inbox set expires_at = 0 where id = ?1", [timed])
        .expect("age the message");
    drop(db);
    assert_eq!(
        s.workbench.message_status(&a.id, &c.id, timed).expect("status"),
        MessageProgress::Queued,
        "expiry runs with the pump, not with a status read"
    );
    s.workbench.interrupt(&c.id).expect("stop");
    s.workbench.send(&c.id, "Go on.").await.expect("resume");
    let events = wait_for(&s.workbench, &c.id, |events| !states(events, timed).is_empty()).await;
    assert_eq!(states(&events, timed), [(InboxStatus::Expired, Some("ttl".into()))]);
    assert!(carriers(&events, timed).is_empty());

    // One notice each, in the sender's own inbox, and both turns back.
    let notices = wait_for(&s.workbench, &a.id, |events| {
        events
            .iter()
            .filter(|e| {
                matches!(
                    &e.event,
                    WbEvent::InboxSent {
                        relation: InboxRelation::Notice,
                        ..
                    }
                )
            })
            .count()
            == 2
    })
    .await;
    let texts: Vec<String> = notices
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::InboxSent {
                relation: InboxRelation::Notice,
                text,
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&format!(
        "Your message i_{archived} to \"{}\" expired: that session was archived.",
        b.title
    )));
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with(&format!("Your message i_{timed} ")) && text.ends_with("within 24 hours."))
    );
    assert_eq!(turns_left(&s, &a.id), before);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// A retry with a key finds the first message while its time to live runs; the same key after it sends a new one.
#[tokio::test]
async fn a_key_reused_after_its_time_to_live_sends_again() {
    let s = setup("inbox-key-ttl", Limits::default());
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    let send = || {
        s.workbench
            .send_to_session(&a.id, &b.id, "Check the build.", Some("k1"))
    };
    let first = send().await.expect("sent").message_id.expect("id");
    assert_eq!(send().await.expect("the retry").message_id, Some(first));
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("open the store");
    db.execute("update inbox set created_at = 0, expires_at = 0 where id = ?1", [first])
        .expect("age the message");
    drop(db);
    let later = send().await.expect("sent again").message_id.expect("id");
    assert_ne!(later, first, "a key past its time to live names a new message");
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// One delivery carries one sender's messages: each carrying `User` row names the sender of every message in it.
#[tokio::test]
async fn a_delivery_names_the_sender_of_every_message_it_carries() {
    let s = setup("inbox-one-sender", Limits::default());
    slow(&s, "1500");
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let c = root(&s, new_root(&s.project, "Reviewer")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    busy(&s, &b.id).await;
    let mut sender_of = std::collections::HashMap::new();
    for (from, text) in [
        (&a, "From the lead."),
        (&c, "From the reviewer."),
        (&a, "Again from the lead."),
    ] {
        let sent = s.workbench.message_session(&from.id, &b.id, text).await.expect("sent");
        assert_eq!(sent.status, MessageStatus::Queued);
        sender_of.insert(sent.message_id.expect("id"), from.id.clone());
    }
    let events = wait_for(&s.workbench, &b.id, |events| {
        sender_of.keys().all(|id| carriers(events, *id).len() == 1)
    })
    .await;
    for event in &events {
        if let WbEvent::User { from, inbox_ids, .. } = &event.event
            && !inbox_ids.is_empty()
        {
            let Some(Sender::Session { thread_id, .. }) = from else {
                panic!("a carrier with no sender: {event:?}")
            };
            for id in inbox_ids {
                assert_eq!(&sender_of[id], thread_id, "message {id} in row {}", event.seq);
            }
        }
    }
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// How many rows of `table` name session `id` in `column`, read from the store's file.
fn rows_of(s: &Setup, table: &str, column: &str, id: &str) -> i64 {
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("open the store");
    db.query_row(
        &format!("select count(*) from {table} where {column} = ?1"),
        [id],
        |row| row.get(0),
    )
    .expect("count")
}

/// Deleting the recipient bounces its waiting messages, and leaves no inbox row or event of it. A keyed child started
/// again under the same id starts with an empty inbox.
#[tokio::test]
async fn a_deleted_recipient_bounces_its_inbox_and_leaves_nothing() {
    let s = setup("inbox-delete", Limits::default());
    let lead = root(&s, new_root(&s.project, "Lead")).await;
    let keyed = |prompt: &str| nexus_workbench::StartChild {
        key: Some("builder".into()),
        ..child(nexus_workbench::event::SessionAgent::Claude, prompt)
    };
    // A peer's message waits in the inbox; the parent's would steer the busy child's turn.
    let peer = root(&s, new_root(&s.project, "Reviewer")).await;
    let worker = finished_child(&s, &lead.id, keyed("Build it")).await;
    busy(&s, &worker.id).await;
    let sent = s
        .workbench
        .message_session(&peer.id, &worker.id, "Check this.")
        .await
        .expect("sent");
    assert_eq!(sent.status, MessageStatus::Queued);
    let id = sent.message_id.expect("id");

    // Confirmed, as the person's Delete is: the fake agent's commits are not pushed.
    s.workbench
        .delete_thread_with_options(&worker.id, true)
        .await
        .expect("deleted");
    let bounce = format!(
        "Your message i_{id} to \"{}\" expired: that session was deleted.",
        worker.title
    );
    wait_for(&s.workbench, &peer.id, |events| {
        events.iter().any(
            |e| matches!(&e.event, WbEvent::InboxSent { relation: InboxRelation::Notice, text, .. } if *text == bounce),
        )
    })
    .await;
    // Nothing writes under the deleted id afterwards.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(rows_of(&s, "inbox", "thread_id", &worker.id), 0);
    assert_eq!(rows_of(&s, "events", "thread_id", &worker.id), 0);

    let again = finished_child(&s, &lead.id, keyed("Build it again")).await;
    assert_eq!(again.id, worker.id);
    let events = s.workbench.events(&again.id, 0).expect("events");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.event, WbEvent::InboxSent { .. } | WbEvent::InboxState { .. })),
        "{events:#?}"
    );
    assert_eq!(rows_of(&s, "inbox", "thread_id", &again.id), 0);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Invariant 11: Backpressure: the 21st waiting message from one session to another is refused with `inbox_full`, and spends
/// no turn.
#[tokio::test]
async fn the_twenty_first_waiting_message_is_refused() {
    let s = setup("inbox-full", Limits::default());
    let a = root(&s, new_root(&s.project, "Lead")).await;
    let b = root(&s, new_root(&s.project, "Worker")).await;
    let other = root(&s, new_root(&s.project, "Other")).await;
    busy(&s, &b.id).await;
    for n in 0..20 {
        s.workbench
            .message_session(&a.id, &b.id, &format!("Check {n}."))
            .await
            .expect("room left");
    }
    let refused = s
        .workbench
        .message_session(&a.id, &b.id, "One more.")
        .await
        .expect_err("full");
    assert_eq!(refused.code, OrchCode::InboxFull);
    // Another sender still has room.
    s.workbench
        .message_session(&other.id, &b.id, "Mine.")
        .await
        .expect("another sender's own limit");
    s.workbench.interrupt(&b.id).expect("stop");
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}

/// Pauses the tree of `lead` with one empty wait on `child`.
async fn pause_with_a_wait(s: &Setup, lead: &str, child: &str) {
    let wait = Wait {
        session_ids: Some(vec![child.into()]),
        timeout: std::time::Duration::from_secs(1),
        mode: WaitMode::All,
    };
    let got = s.workbench.wait_children(lead, wait).await.expect("wait");
    assert!(got.timed_out && got.results.is_empty(), "{got:?}");
    let paused = s.workbench.message_child(lead, child, "Go on").await;
    assert_eq!(paused.err().map(|e| e.code), Some(OrchCode::Paused));
}

fn one_empty_wait() -> Limits {
    Limits {
        max_idle_waits: Some(1),
        ..Limits::default()
    }
}

/// `peer`'s message to `id`, which is at work: it waits in the inbox. Its id.
async fn leave_message(s: &Setup, peer: &str, id: &str) -> i64 {
    let sent = s
        .workbench
        .message_session(peer, id, "Check the build.")
        .await
        .expect("send");
    assert_eq!(sent.status, MessageStatus::Queued);
    sent.message_id.expect("an inbox id")
}

/// The message `message` starts no turn on `id`, whose first turn ended in a paused tree.
async fn assert_held(s: &Setup, id: &str, message: i64) {
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let events = s.workbench.events(id, 0).expect("events");
    assert_eq!(starts(&events), 1, "a paused tree starts no turn by itself");
    assert!(carriers(&events, message).is_empty());
}

/// A message that waited for a busy child when empty waits paused the tree stays in the inbox after the child's turn.
/// The person's message to the root ends the pause and lets it through.
#[tokio::test]
async fn a_waiting_message_starts_no_turn_in_a_paused_tree() {
    let s = setup("inbox-paused", one_empty_wait());
    slow(&s, "8000");
    let peer = root(&s, new_root(&s.project, "Peer")).await;
    let lead = root_at_work(&s, new_root(&s.project, "relay Plan the release")).await;
    let child = start(&s, &lead.id, SessionAgent::Claude, "Holder", "slow Hold on").await;
    s.wait_for_event(&child.id, |events| {
        events.iter().any(|e| matches!(e.event, WbEvent::Usage { .. }))
    })
    .await;
    let message = leave_message(&s, &peer.id, &child.id).await;
    pause_with_a_wait(&s, &lead.id, &child.id).await;
    s.wait_for_event(&child.id, |events| turn_ends(events).len() == 1).await;
    assert_held(&s, &child.id, message).await;

    end_relay(&s, &lead.id).await;
    s.workbench.send(&lead.id, "Go on").await.expect("the person writes");
    let events = s.wait_for_event(&child.id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(carriers(&events, message).len(), 1);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Higher limits end the pause too: the message that the pause held goes at once.
#[tokio::test]
async fn new_limits_that_end_a_pause_deliver_the_waiting_message() {
    let s = setup("inbox-unpaused", one_empty_wait());
    let peer = root(&s, new_root(&s.project, "Peer")).await;
    let lead = root_at_work(&s, new_root(&s.project, "relay Plan the release")).await;
    let child = start(&s, &lead.id, SessionAgent::Claude, "Holder", "slow Hold on").await;
    s.wait_for_event(&child.id, |events| {
        events.iter().any(|e| matches!(e.event, WbEvent::Usage { .. }))
    })
    .await;
    let message = leave_message(&s, &peer.id, &lead.id).await;
    pause_with_a_wait(&s, &lead.id, &child.id).await;
    end_relay(&s, &lead.id).await;
    assert_held(&s, &lead.id, message).await;

    s.workbench.set_orchestration_limits(Limits::default());
    let events = s
        .wait_for_event(&lead.id, |events| !carriers(events, message).is_empty())
        .await;
    assert_eq!(carriers(&events, message).len(), 1);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
