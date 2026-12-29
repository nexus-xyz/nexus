//! Conversation edits driven by stand-in agent processes.
use crate::support;

#[path = "message_rewind/seed.rs"]
mod seed;
#[path = "message_rewind/seed_followups.rs"]
mod seed_followups;

use nexus_workbench::event::{
    Decision, PermissionMode, SessionAgent, StoredEvent, ThreadStatus, TurnStatus, Via, WbEvent,
};
use nexus_workbench::files_back::FilesBack;
use nexus_workbench::process;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, NewThread, Workbench};
use support::*;

async fn fixture(name: &str) -> (Setup, String) {
    fixture_in(name, false).await
}

async fn fixture_in(name: &str, repository: bool) -> (Setup, String) {
    let s = setup_with(name, bounded(), repository, |config| config);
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
                files: None,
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
    acp_edit_fixture_in(false).await
}

async fn acp_edit_fixture_in(repository: bool) -> (Setup, String, i64) {
    let s = setup_with("rewind-acp", Default::default(), repository, |config| config);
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

/// A session in a repository with three turns. `edited.txt` said "then" in all of them, and the person made it "now"
/// after the last one. The agent made `notes.txt` in the third. The answer has the third message and the end of the second turn.
async fn with_files(name: &str) -> (Setup, String, i64, i64) {
    let (s, id) = fixture_in(name, true).await;
    let repo = s.root.join("repo");
    let write = |name: &str, text: &str| std::fs::write(repo.join(name), text).expect("rewind fixture");
    write("edited.txt", "then");
    for (ends, text) in [(2, "second prompt"), (3, "third prompt, an edit")] {
        s.workbench.send(&id, text).await.expect("rewind fixture");
        if ends == 3 {
            // The fake says that it makes the file, and leaves the disk alone.
            let request = approval(&s.workbench, &id).await;
            write("notes.txt", "one\n");
            s.workbench
                .approve(&id, &request, Decision::Allow, None, None, None)
                .expect("rewind fixture");
        }
        wait_for(&s.workbench, &id, |e| turn_ends(e).len() == ends).await;
        until("idle", || thread(&s.workbench, &id).status == ThreadStatus::Idle).await;
        // The end of a turn is in the log before its files are.
        for _ in 0..400 {
            if s.workbench
                .changed_turns(&id)
                .await
                .is_ok_and(|turns| turns.len() == ends)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    }
    write("edited.txt", "now");
    let events = s.workbench.events(&id, 0).expect("rewind fixture");
    let user = |e: &&StoredEvent| matches!(e.event, WbEvent::User { .. });
    let to = events.iter().rfind(user).expect("rewind fixture").seq;
    (s, id, to, turn_end_seqs(&events)[1])
}

fn files(s: &Setup) -> (Option<String>, Option<String>) {
    let read = |name: &str| std::fs::read_to_string(s.root.join("repo").join(name)).ok();
    (read("edited.txt"), read("notes.txt"))
}

fn names(s: &Setup) -> Vec<String> {
    let entries = std::fs::read_dir(s.root.join("repo")).expect("rewind fixture");
    let mut names: Vec<String> = entries
        .map(|entry| {
            entry
                .expect("rewind fixture")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// What `edited.txt` said in each copy from before a restore.
fn copies(s: &Setup) -> Vec<String> {
    let repo = s.root.join("repo");
    let git = |args: &[&str]| {
        let output = process::command("git").arg("-C").arg(&repo).args(args).output();
        String::from_utf8(output.expect("rewind fixture").stdout).expect("rewind fixture")
    };
    let refs = git(&["for-each-ref", "--format=%(refname)", "refs/nexus/checkpoints"]);
    let copies = refs.lines().filter(|name| {
        let last = name.rsplit('/').next();
        last.is_some_and(|last| last.contains('k'))
    });
    copies
        .map(|name| git(&["show", &format!("{name}:edited.txt")]))
        .collect()
}

/// `edited.txt` changed after the last turn, so going back always loses that.
fn back(files: u32, stayed: &[&str]) -> FilesBack {
    let stayed = stayed.iter().map(|path| path.to_string()).collect();
    let edited = vec!["edited.txt".to_owned()];
    FilesBack { files, stayed, edited }
}

#[tokio::test]
async fn a_new_file_that_nothing_shows_as_the_agents_stays_and_is_named() {
    let (s, id, to, turn) = with_files("rewind-files-mine").await;
    let mine = s.root.join("repo/mine.txt");
    std::fs::write(&mine, "the person's").expect("rewind fixture");
    let count = || s.workbench.rewind_with_files_preview(&id, to, turn);
    assert_eq!(count().await, Ok(back(2, &["mine.txt"])));
    // The person changes the agent's file too, so it is not the agent's any more.
    std::fs::write(s.root.join("repo/notes.txt"), "the person's").expect("rewind fixture");
    let expected = back(1, &["mine.txt", "notes.txt"]);
    assert_eq!(count().await, Ok(expected.clone()));
    assert_eq!(
        files(&s),
        (Some("now".into()), Some("the person's".into())),
        "it only counts"
    );
    assert_eq!(s.workbench.rewind_with_files(&id, to, turn).await, Ok(expected));
    assert_eq!(files(&s), (Some("then".into()), Some("the person's".into())));
    assert_eq!(std::fs::read_to_string(&mine).ok(), Some("the person's".into()));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn going_back_with_the_files_does_both() {
    let (s, id, to, turn) = with_files("rewind-files").await;
    let counted = s.workbench.rewind_with_files_preview(&id, to, turn).await;
    assert_eq!((counted, copies(&s)), (Ok(back(2, &[])), vec![]), "it only counts");
    let preview = s.workbench.revert_preview(&id, turn).await;
    assert_eq!(preview, Ok(back(2, &[])), "a restore says the same");
    assert_eq!(s.workbench.rewind_with_files(&id, to, turn).await, Ok(back(2, &[])));
    assert_eq!(files(&s), (Some("then".into()), None));
    assert_eq!(names(&s), [".git", "edited.txt"], "nothing of the way back stays");
    assert_eq!(copies(&s), ["now"], "the person can still get their edit");
    let events = s.workbench.events(&id, 0).expect("rewind fixture");
    let last = events.last().map(|e| &e.event);
    assert!(
        matches!(last, Some(WbEvent::Rewind { before, cursor: Some(_), files: Some(2) }) if *before == to),
        "{last:?}"
    );
    // The agent goes on from the second turn, and the next turn changed none of these files.
    s.workbench.send(&id, "another prompt").await.expect("rewind fixture");
    let events = wait_for(&s.workbench, &id, |e| turn_ends(e).len() == 4).await;
    let said = events.iter().rev().find_map(|e| match &e.event {
        WbEvent::Text { text, .. } => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(said, Some("Message 3 of this thread."));
    let end = *turn_end_seqs(&events).last().expect("rewind fixture");
    let changes = s.workbench.changes(&id, Some(end)).await.expect("rewind fixture");
    assert!(!changes.diff.contains("edited.txt"), "{}", changes.diff);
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
                files: None,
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

#[tokio::test]
async fn when_the_conversation_cannot_go_back_the_files_stay_too() {
    let (s, id, to, turn) = with_files("rewind-files-fails").await;
    let before = s.workbench.events(&id, 0).expect("rewind fixture").len();
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("rewind fixture");
    db.execute_batch("create trigger reject_rewind before insert on events when json_extract(new.body, '$.kind') = 'rewind' begin select raise(abort, 'fixture failure'); end;").expect("rewind fixture");
    let refused = s.workbench.rewind_with_files(&id, to, turn).await;
    let refused = refused.expect_err("the cut cannot be written");
    assert!(refused.reason.contains("Nothing changed"), "{refused:?}");
    assert_eq!(refused.left, Vec::<String>::new());
    assert_eq!(files(&s), (Some("now".into()), Some("one\n".into())));
    assert_eq!(names(&s), [".git", "edited.txt", "notes.txt"]);
    assert_eq!(s.workbench.events(&id, 0).expect("rewind fixture").len(), before);
    // The same press works once the reason is gone.
    db.execute_batch("drop trigger reject_rewind").expect("rewind fixture");
    assert_eq!(s.workbench.rewind_with_files(&id, to, turn).await, Ok(back(2, &[])));
    assert_eq!(files(&s), (Some("then".into()), None));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_turn_that_is_not_the_last_one_before_the_message_changes_nothing() {
    let (s, id, to, turn) = with_files("rewind-files-turn").await;
    let events = s.workbench.events(&id, 0).expect("rewind fixture");
    let ends = turn_end_seqs(&events);
    assert!(s.workbench.is_live(&id));
    for other in [ends[0], ends[2], turn + 1] {
        assert!(s.workbench.rewind_with_files(&id, to, other).await.is_err(), "{other}");
    }
    assert_eq!(files(&s), (Some("now".into()), Some("one\n".into())));
    assert_eq!(s.workbench.events(&id, 0).expect("rewind fixture").len(), events.len());
    assert!(s.workbench.is_live(&id), "a refusal leaves the idle agent as it is");
    // The two older calls cannot do it: the first takes the message out of the conversation, so the second is refused.
    let first = s.workbench.revert_to_turn(&id, turn).await;
    assert_eq!(first.map(|went| went.files), Ok(2));
    let second = s.workbench.rewind_message(&id, to);
    let second = tokio::time::timeout(std::time::Duration::from_secs(20), second);
    let second = second.await.expect("it answers");
    assert!(second.is_err_and(|reason| reason.contains("no longer part")));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
