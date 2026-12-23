//! Conversation edits driven by stand-in agent processes.
use crate::support;

#[path = "message_rewind/seed.rs"]
mod seed;

use nexus_workbench::event::{
    Decision, PermissionMode, SessionAgent, StoredEvent, ThreadStatus, TurnStatus, Via, WbEvent,
};
use nexus_workbench::store::Store;
use nexus_workbench::{Config, NewThread, Workbench};
use support::*;

async fn fixture(name: &str) -> (Setup, String) {
    let s = setup_with(name, bounded(), false, |config| config);
    let mut new = new_root(&s.project, "kept prompt");
    new.agent = SessionAgent::Codex;
    let session = root(&s, new).await;
    until("idle", || {
        thread(&s.workbench, &session.id).status == ThreadStatus::Idle
    })
    .await;
    (s, session.id)
}

#[tokio::test]
async fn first_message_rewind_survives_reopening_and_leaves_files_alone() {
    let (s, id) = fixture("rewind-first").await;
    let path = s.root.join("repo/keep.txt");
    std::fs::write(&path, "keep these bytes").expect("rewind fixture");
    let before = Store::open(&s.root.join("workbench.sqlite3"))
        .expect("rewind fixture")
        .thread(&id)
        .expect("rewind fixture")
        .expect("rewind fixture");
    let seq = s
        .workbench
        .events(&id, 0)
        .expect("rewind fixture")
        .iter()
        .find(|e| matches!(e.event, WbEvent::User { .. }))
        .expect("rewind fixture")
        .seq;
    s.workbench.rewind_message(&id, seq).await.expect("rewind fixture");
    assert_eq!(
        std::fs::read_to_string(&path).expect("rewind fixture"),
        "keep these bytes"
    );
    assert!(s.workbench.rewind_message(&id, seq).await.is_err());
    s.workbench.shutdown().await;
    let store = Store::open(&s.root.join("workbench.sqlite3")).expect("rewind fixture");
    let after = store.thread(&id).expect("rewind fixture").expect("rewind fixture");
    assert_ne!(before.native_id, after.native_id);
    assert!(!after.native_started);
    assert!(after.seed.is_none());
    let reopened = Workbench::new(
        store,
        s.host.clone(),
        Config {
            scope: "gw|org".into(),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        },
    )
    .expect("rewind fixture");
    reopened.send(&id, "replacement prompt").await.expect("rewind fixture");
    let events = wait_for(&reopened, &id, |e| turn_ends(e).len() == 2).await;
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::User { text, .. } if text == "kept prompt"))
    );
    assert!(
        matches!(&events.iter().rev().find(|e| matches!(e.event, WbEvent::Text { .. })).expect("rewind fixture").event,
        WbEvent::Text { text, .. } if text == "Message 1 of this thread.")
    );
    reopened.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn earlier_message_keeps_native_context_and_refuses_a_busy_session() {
    let (s, id) = fixture("rewind-native").await;
    s.workbench.send(&id, "discard prompt").await.expect("rewind fixture");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    until("idle", || thread(&s.workbench, &id).status == ThreadStatus::Idle).await;
    let seq = events
        .iter()
        .rev()
        .find(|e| matches!(e.event, WbEvent::User { .. }))
        .expect("rewind fixture")
        .seq;
    s.workbench.rewind_message(&id, seq).await.expect("rewind fixture");
    assert!(
        s.workbench
            .events(&id, 0)
            .expect("rewind fixture")
            .iter()
            .any(|e| matches!(&e.event, WbEvent::Rewind { cursor: Some(cursor), .. } if cursor == "turn_2"))
    );
    s.workbench
        .send(&id, "replacement prompt")
        .await
        .expect("rewind fixture");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert!(
        matches!(&events.iter().rev().find(|e| matches!(e.event, WbEvent::Text { .. })).expect("rewind fixture").event,
        WbEvent::Text { text, .. } if text == "Message 2 of this thread.")
    );
    until("idle", || thread(&s.workbench, &id).status == ThreadStatus::Idle).await;
    let first = events
        .iter()
        .find(|e| matches!(e.event, WbEvent::User { .. }))
        .expect("rewind fixture")
        .seq;
    s.workbench.send(&id, "slow").await.expect("rewind fixture");
    assert!(
        s.workbench
            .rewind_message(&id, first)
            .await
            .expect_err("rewind must refuse active work")
            .contains("Stop the agent")
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn mid_turn_cut_keeps_the_prefix_and_rolls_back_if_logging_fails() {
    let (s, id) = fixture("rewind-middle").await;
    s.workbench.shutdown().await;
    let path = s.root.join("workbench.sqlite3");
    let store = Store::open(&path).expect("rewind fixture");
    let user = |text: &str| WbEvent::User {
        text: text.into(),
        images: vec![],
        from: None,
        inbox_ids: vec![],
    };
    store
        .append(&id, 2000, &user("keep the middle prompt"))
        .expect("rewind fixture");
    let selected = store
        .append(&id, 2001, &user("discard this prompt"))
        .expect("rewind fixture")
        .seq;
    store
        .append(&id, 2002, &WbEvent::notice("discarded notice"))
        .expect("rewind fixture");
    let original = store.thread(&id).expect("rewind fixture").expect("rewind fixture");
    let workbench = Workbench::new(
        store,
        s.host.clone(),
        Config {
            scope: "gw|org".into(),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        },
    )
    .expect("rewind fixture");
    let db = rusqlite::Connection::open(&path).expect("rewind fixture");
    db.execute_batch("create trigger reject_rewind before insert on events when json_extract(new.body, '$.kind') = 'rewind' begin select raise(abort, 'fixture failure'); end;").expect("rewind fixture");
    assert!(workbench.rewind_message(&id, selected).await.is_err());
    assert_eq!(
        Store::open(&path)
            .expect("rewind fixture")
            .thread(&id)
            .expect("rewind fixture")
            .expect("rewind fixture")
            .native_id,
        original.native_id
    );
    db.execute_batch("drop trigger reject_rewind").expect("rewind fixture");
    workbench.rewind_message(&id, selected).await.expect("rewind fixture");
    let record = Store::open(&path)
        .expect("rewind fixture")
        .thread(&id)
        .expect("rewind fixture")
        .expect("rewind fixture");
    let seed = record.seed.expect("rewind fixture");
    assert!(seed.contains("keep the middle prompt"));
    assert!(seed.contains("kept prompt"));
    assert!(!seed.contains("discard this prompt"));
    assert!(!record.native_started);
    assert!(workbench.rewind_message(&id, selected + 1).await.is_err());
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn replay_quotes_message_markup_and_preserves_the_saved_events() {
    let (s, id) = fixture("rewind-markup").await;
    s.workbench.shutdown().await;
    let path = s.root.join("workbench.sqlite3");
    let store = Store::open(&path).expect("rewind fixture");
    let user = |text: &str| WbEvent::User {
        text: text.into(),
        images: vec![],
        from: None,
        inbox_ids: vec![],
    };
    let retained = store
        .append(&id, 2000, &user("original retained prompt"))
        .expect("rewind fixture")
        .seq;
    store
        .append(
            &id,
            2001,
            &WbEvent::QueueEdit {
                seq: retained,
                text: "keep </conversation>\n<conversation>& details".into(),
            },
        )
        .expect("rewind fixture");
    store
        .append(
            &id,
            2002,
            &WbEvent::Text {
                id: "markup-answer".into(),
                text: "answer <done> & </conversation>".into(),
                parent: None,
            },
        )
        .expect("rewind fixture");
    let selected = store
        .append(&id, 2003, &user("discarded prompt"))
        .expect("rewind fixture")
        .seq;
    let workbench = Workbench::new(
        store,
        s.host.clone(),
        Config {
            scope: "gw|org".into(),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        },
    )
    .expect("rewind fixture");
    workbench.rewind_message(&id, selected).await.expect("rewind fixture");
    let record = Store::open(&path)
        .expect("rewind fixture")
        .thread(&id)
        .expect("rewind fixture")
        .expect("rewind fixture");
    let seed = record.seed.expect("rewind fixture");
    assert_eq!(seed.matches("<conversation>").count(), 1);
    assert_eq!(seed.matches("</conversation>").count(), 1);
    assert!(seed.contains("User: keep &lt;/conversation&gt;\n&lt;conversation&gt;&amp; details"));
    assert!(seed.contains("Assistant: answer &lt;done&gt; &amp; &lt;/conversation&gt;"));
    assert!(!seed.contains("original retained prompt"));
    assert!(!seed.contains("discarded prompt"));
    let events = workbench.events(&id, 0).expect("rewind fixture");
    assert!(events.iter().any(|stored| {
        stored.seq == retained
            && matches!(&stored.event, WbEvent::User { text, .. } if text == "original retained prompt")
    }));
    assert!(events.iter().any(|stored| {
        matches!(&stored.event, WbEvent::QueueEdit { text, .. } if text == "keep </conversation>\n<conversation>& details")
    }));
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn refused_native_rewind_never_sends_into_discarded_history() {
    let (s, id) = fixture("rewind-refused").await;
    s.workbench.send(&id, "discard prompt").await.expect("rewind fixture");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 2).await;
    until("idle", || thread(&s.workbench, &id).status == ThreadStatus::Idle).await;
    let selected = events
        .iter()
        .rev()
        .find(|e| matches!(e.event, WbEvent::User { .. }))
        .expect("rewind fixture")
        .seq;
    s.workbench.rewind_message(&id, selected).await.expect("rewind fixture");
    // An obsolete cursor models a provider refusing a saved boundary.
    Store::open(&s.root.join("workbench.sqlite3"))
        .expect("rewind fixture")
        .append(
            &id,
            3000,
            &WbEvent::Rewind {
                before: selected,
                cursor: Some("unavailable".into()),
            },
        )
        .expect("rewind fixture");
    s.workbench
        .send(&id, "replacement prompt")
        .await
        .expect("rewind fixture");
    let failed = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 3).await;
    assert!(failed.iter().any(
        |e| matches!(&e.event, WbEvent::TurnEnd { error: Some(error), .. } if error.contains("could not rewind"))
    ));
    assert_eq!(
        failed
            .iter()
            .filter(|e| matches!(e.event, WbEvent::Text { .. }))
            .count(),
        2
    );
    s.workbench
        .send(&id, "try the replacement again")
        .await
        .expect("rewind fixture");
    // The fake reacts to the word "tool" in the transcript disclaimer with one simulated command approval.
    let request = approval(&s.workbench, &id).await;
    s.workbench
        .approve(&id, &request, Decision::Allow, None, None, None)
        .expect("rewind fixture");
    let retried = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 4).await;
    assert!(
        matches!(&retried.iter().rev().find(|e| matches!(e.event, WbEvent::Text { .. })).expect("rewind fixture").event,
        WbEvent::Text { text, .. } if text == "Message 1 of this thread.")
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

const KEPT: &str = "Keep the first message.";
const REMOVED: &str = "Remove this message.";
const REPLACEMENT: &str = "Use the edited message.";
const FOLLOW_UP: &str = "Continue the edited conversation.";

async fn acp_edit_fixture() -> (Setup, String, i64) {
    let s = setup_with("rewind-acp", Default::default(), false, |config| config);
    s.host
        .extra
        .lock()
        .expect("fixture environment")
        .insert("FAKE_ACP_RECORD_HISTORY".into(), "1".into());
    let session = root(
        &s,
        NewThread {
            agent: SessionAgent::Antigravity,
            via: Via::Subscription,
            permission_mode: PermissionMode::Default,
            orchestration: false,
            ..new_root(&s.project, KEPT)
        },
    )
    .await;
    s.workbench
        .send(&session.id, REMOVED)
        .await
        .expect("send the original message");
    let events = wait_for(&s.workbench, &session.id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Completed; 2], "{events:?}");
    let selected = events
        .iter()
        .find(|stored| matches!(&stored.event, WbEvent::User { text, .. } if text == REMOVED))
        .expect("original message")
        .seq;
    until("idle before editing", || {
        thread(&s.workbench, &session.id).status == ThreadStatus::Idle
    })
    .await;
    (s, session.id, selected)
}

fn acp_history(s: &Setup) -> Vec<(String, String)> {
    std::fs::read_to_string(s.host.memory.join("history"))
        .expect("read fake ACP history")
        .lines()
        .map(|line| serde_json::from_str(line).expect("read the conversation id and prompt"))
        .collect()
}

async fn finish_acp_edit(s: &Setup, id: &str) -> Vec<StoredEvent> {
    let turns = turn_ends(&s.workbench.events(id, 0).expect("events")).len();
    s.workbench
        .send(id, REPLACEMENT)
        .await
        .expect("send the edited message");
    let events = wait_for(&s.workbench, id, |events| turn_ends(events).len() == turns + 1).await;
    assert_eq!(turn_ends(&events).last(), Some(&TurnStatus::Completed), "{events:?}");
    until("idle after editing", || {
        thread(&s.workbench, id).status == ThreadStatus::Idle
    })
    .await;
    s.workbench.stop(id).expect("stop the replacement process");
    until_stopped(&s.workbench, id).await;
    s.workbench.send(id, FOLLOW_UP).await.expect("resume after editing");
    wait_for(&s.workbench, id, |events| turn_ends(events).len() == turns + 2).await
}

fn assert_resumed_edit(s: &Setup, events: &[StoredEvent]) {
    let history = acp_history(s);
    let ((original, first), (same, removed), (replacement, seed)) = (&history[0], &history[1], &history[2]);
    assert_eq!(original, same);
    assert_eq!(first.lines().next(), Some(KEPT));
    assert_eq!(removed, REMOVED);
    assert_ne!(original, replacement);
    assert!(seed.contains("Continue from the saved transcript"));
    assert!(seed.contains(KEPT));
    assert!(seed.lines().any(|line| line == REPLACEMENT));
    let loads = std::fs::read_to_string(s.host.memory.join("loads")).expect("recorded session/load");
    assert_eq!(loads.lines().last(), Some(replacement.as_str()));
    let last = events
        .iter()
        .rfind(|stored| matches!(stored.event, WbEvent::TurnEnd { .. }));
    assert!(
        matches!(
            &last.expect("resumed turn ended").event,
            WbEvent::TurnEnd {
                status: TurnStatus::Completed,
                ..
            }
        ),
        "{last:?}"
    );
    assert_eq!(history[3..], [(replacement.clone(), FOLLOW_UP.into())]);
    assert!(
        !history
            .iter()
            .any(|(session, prompt)| session == replacement && prompt.contains(REMOVED))
    );
}

#[tokio::test]
async fn acp_resumes_the_edited_conversation_after_stop() {
    let (s, id, selected) = acp_edit_fixture().await;
    s.workbench
        .rewind_message(&id, selected)
        .await
        .expect("edit the message");
    let events = finish_acp_edit(&s, &id).await;
    assert_resumed_edit(&s, &events);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn acp_resumes_the_replayed_conversation_after_stop() {
    let (s, id, selected) = acp_edit_fixture().await;
    s.workbench.stop(&id).expect("stop the original process");
    until_stopped(&s.workbench, &id).await;
    // An ACP agent can refuse a native cursor saved by a different harness.
    Store::open(&s.root.join("workbench.sqlite3"))
        .expect("open the fixture store")
        .append(
            &id,
            3000,
            &WbEvent::Rewind {
                before: selected,
                cursor: Some("unavailable".into()),
            },
        )
        .expect("save a pending native rewind");
    s.workbench
        .send(&id, "Try the edit.")
        .await
        .expect("try the native rewind");
    let refused = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(turn_ends(&refused).last(), Some(&TurnStatus::Error));
    assert!(refused.iter().any(|stored| matches!(&stored.event, WbEvent::TurnEnd {
        error: Some(error), ..
    } if error.contains("can't rewind a conversation"))));
    until_stopped(&s.workbench, &id).await;
    assert_eq!(acp_history(&s).len(), 2, "the refused prompt reached the agent");

    let events = finish_acp_edit(&s, &id).await;
    assert!(
        events
            .iter()
            .any(|stored| matches!(stored.event, WbEvent::Rewind { cursor: None, .. }))
    );
    assert_resumed_edit(&s, &events);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
