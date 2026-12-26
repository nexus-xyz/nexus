//! Every way a message can reach a session whose borrowed folder is gone: a kept message, a turn that Nexus starts,
//! and another session's message. None starts an agent, and each says why in the same plain words.
use super::*;
use crate::driver::Say;
use crate::event::{InboxRelation, InboxStatus};
use crate::linked::OrchCode;
use crate::store::NewInbox;
use crate::{ByNexus, SendContext, StartTurn};

const SENDER: &str = "sender";
const NOT_THERE: &str = "That session's folder is not there any more, so it can't run any more.";

impl Borrowed {
    /// The other app removes the folder. What the session says from then on.
    fn taken_away(&self) -> String {
        std::fs::remove_dir_all(&self.dir).expect("the other app removes it");
        let dir = self.dir.display();
        format!("Another app made this session's folder, and {dir} is not there any more, so it can't run any more.")
    }

    fn log(&self) -> Vec<WbEvent> {
        let events = self.f.wb.events(THREAD, 0).expect("readable");
        events.into_iter().map(|stored| stored.event).collect()
    }

    /// The errors the person sees in the session.
    fn errors(&self) -> Vec<String> {
        let errors = self.log().into_iter().filter_map(|event| match event {
            WbEvent::Error { text, .. } => Some(text),
            _ => None,
        });
        errors.collect()
    }

    fn kept(&self) -> Vec<i64> {
        let kept = self.f.wb.kept(THREAD, None).expect("the kept messages");
        kept.iter().map(|kept| kept.seq).collect()
    }

    /// The person's message in the log. Its number.
    fn said(&self, text: &str) -> i64 {
        self.f.event(THREAD, text);
        self.f.wb.events(THREAD, 0).expect("readable").last().expect("it").seq
    }

    fn started(&self) -> usize {
        self.f.backend.launches.load(Ordering::SeqCst)
    }

    /// Another session in the same project. The person trusts the project, so it may message sessions it did not start.
    fn sender(&self) {
        let identity = &self.f.backend.identity;
        let project = self.f.wb.record(THREAD).expect("thread").summary.project_id;
        self.f.wb.set_claude_trust(&project, true).expect("trusted");
        // A session's project is written once, when the session is made.
        let mut sender = record(SENDER, &identity.scope);
        sender.summary.project_id = project;
        self.f.wb.store().insert_thread(&sender).expect("sender");
        self.f.wb.register_session_sync(SENDER, Some(identity));
        for id in [SENDER, THREAD] {
            self.f
                .wb
                .change(id, |record| record.summary.orchestration = true)
                .expect("saved");
        }
    }
}

fn user(text: &str) -> Say {
    Say::User {
        text: text.into(),
        images: vec![],
    }
}

#[tokio::test]
async fn a_kept_message_stays_kept_and_the_session_says_why() {
    let b = borrowed();
    let seq = b.said("later");
    b.f.wb.keep(THREAD, &[seq]).expect("kept");
    let reason = b.taken_away();

    b.f.wb.send_kept(THREAD, seq).expect("the press is taken");
    let said = async {
        while b.errors().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), said)
        .await
        .expect("the session says why");
    assert_eq!(b.errors(), [reason]);
    assert_eq!(b.kept(), [seq], "the message is not lost");
    assert_eq!(b.started(), 0);
}

/// The exit of a watched command, a subsession's result and an update all start a turn with nobody at the app.
#[tokio::test]
async fn nexus_wakes_no_session_without_its_folder() {
    let b = borrowed();
    b.f.event(THREAD, "from before");
    let reason = b.taken_away();
    let before = b.log().len();

    let context = SendContext {
        by_nexus: Some(ByNexus::Notice(Box::new(WbEvent::notice("The command ended.")))),
        ..SendContext::default()
    };
    let woken =
        b.f.wb
            .send_with(THREAD, "The command ended.", vec![], None, false, context)
            .await;
    assert_eq!(woken.expect_err("no folder to run in"), reason);
    let record = b.f.wb.record(THREAD).expect("thread");
    let result =
        b.f.wb
            .start(record, user("A result"), 1, StartTurn::IDLE_RESULT, 0, None)
            .await;
    assert_eq!(result, Ok(false), "the result waits");
    assert_eq!(b.log().len(), before, "no turn that nobody ran");
    assert_eq!(b.started(), 0);
}

/// The folder can go between the check of a message and the start of its agent, and before a second try.
#[tokio::test]
async fn a_start_looks_for_the_folder_again() {
    let b = borrowed();
    let seq = b.said("go on");
    let reason = b.taken_away();
    let record = b.f.wb.record(THREAD).expect("thread");
    let started =
        b.f.wb
            .start(record, user("go on"), seq, StartTurn::PERSON, 0, None)
            .await;
    assert_eq!(started, Err(reason));
    assert_eq!(b.started(), 0);
}

#[tokio::test]
async fn another_sessions_message_is_refused_and_does_not_wait() {
    for child in [false, true] {
        let b = borrowed();
        b.sender();
        if child {
            b.f.wb
                .change(THREAD, |record| record.summary.parent_thread_id = Some(SENDER.into()))
                .expect("saved");
        }
        assert_eq!(b.f.wb.reach(SENDER, THREAD), Ok(()), "child {child}: it could");
        b.taken_away();

        let sent = b.f.wb.send_to_session(SENDER, THREAD, "look at this", None).await;
        let refused = sent.expect_err("nobody will read it");
        assert_eq!(
            (refused.code, refused.message.as_str()),
            (OrchCode::BadInput, NOT_THERE),
            "child {child}"
        );
        let reach = b.f.wb.reach(SENDER, THREAD).expect_err("a list says the same");
        assert_eq!(reach.message, NOT_THERE, "child {child}");
        let waiting = b.f.wb.store().inbox_pending(THREAD, 9).expect("the inbox");
        assert!(waiting.is_empty(), "child {child}: {waiting:?}");
        assert_eq!(b.started(), 0);
    }
}

/// A message taken before the folder went stays where its sender can take it back, and starts nothing.
#[tokio::test]
async fn another_sessions_message_that_waits_starts_nothing() {
    let b = borrowed();
    b.sender();
    let now = crate::now_ms();
    let waits = NewInbox {
        thread_id: THREAD,
        sender_id: SENDER,
        sender_title: "Sender",
        relation: InboxRelation::Peer,
        body: "look at this",
        idem_key: None,
        created_at: now,
        expires_at: now + 60_000,
        counted: false,
        next_turn_only: false,
    };
    let id = b.f.wb.store().inbox_insert(&waits).expect("in the inbox");
    let reason = b.taken_away();
    let before = b.log().len();

    assert_eq!(b.f.wb.pump_inbox(THREAD).await, Err(reason));
    let row = b.f.wb.store().inbox_row(id).expect("the inbox").expect("the message");
    assert_eq!(row.state, InboxStatus::Pending);
    assert_eq!(b.log().len(), before);
    assert_eq!(b.started(), 0);
}
