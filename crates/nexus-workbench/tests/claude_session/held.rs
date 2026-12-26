//! A message that the person holds themselves stays, whatever happens to the line it is in. These tests call what an
//! app calls: `sendSessionMessage` and `changeQueuedMessage`.

use nexus_protocol::args::{ChangeQueuedMessageArgs, MessageDelivery, QueueChange, SendSessionMessageArgs};
use nexus_protocol::session::{HeldBy, QueuedMessage};
use nexus_workbench::api::Api;
use nexus_workbench::session_feed::Feed;

use crate::support::until;

use super::waiting::{assert_waits, end, read, turn_starts};
use super::*;

struct App {
    api: Api,
    workbench: Workbench,
    id: String,
}

impl App {
    fn of(s: &Setup, workbench: &Workbench, id: &str) -> App {
        App {
            api: crate::api::api_for(workbench.clone(), s.root.clone()),
            workbench: workbench.clone(),
            id: id.into(),
        }
    }

    /// Sends `text`, which is its own idempotency key. Answers the message's turn.
    async fn send(&self, text: &str, delivery: Option<MessageDelivery>) -> String {
        let args = SendSessionMessageArgs {
            session: self.id.clone(),
            text: text.into(),
            attachments: vec![],
            turn: None,
            team: None,
            web_search: None,
            delivery,
            idempotency_key: text.into(),
        };
        let sent = self.api.send_session_message(&args).await;
        sent.unwrap_or_else(|e| panic!("{text}: {e:?}")).turn
    }

    async fn change(&self, message: &str, change: QueueChange) {
        let args = ChangeQueuedMessageArgs {
            session: self.id.clone(),
            message: message.into(),
            change: change.clone(),
            idempotency_key: "each is new".into(),
        };
        let changed = self.api.change_queued_message(args).await;
        changed.unwrap_or_else(|e| panic!("{change:?}: {e:?}"));
    }

    async fn hold(&self, message: &str, held: bool) {
        self.change(message, QueueChange::Hold { held }).await;
    }

    async fn stop_turn(&self) {
        self.api.interrupt(&self.id).expect("stop");
        self.ends(1).await;
        until_idle(&self.workbench, &self.id).await;
    }

    async fn ends(&self, turns: usize) -> Vec<StoredEvent> {
        wait_for(&self.workbench, &self.id, |events| turn_ends(events).len() == turns).await
    }

    /// What an app that opens the session now hears of the messages that wait.
    fn waiting(&self) -> Vec<QueuedMessage> {
        let events = self.workbench.events(&self.id, 0).expect("events");
        let head = events.last().map_or(0, |last| last.seq);
        let feed = self.workbench.feed_session(&self.id, head.unsigned_abs());
        let (mut feed, _) = feed.expect("a read").expect("the session");
        let Feed::Live(live) = feed.next(&self.workbench, true).expect("a read") else {
            panic!("no live state");
        };
        live.queue.expect("the queue")
    }

    /// The words of each one, and its hold.
    fn queue(&self) -> Vec<(String, bool)> {
        let queue = self.waiting().into_iter();
        queue.map(|message| (message.text, message.held)).collect()
    }

    /// Who holds each one.
    fn holders(&self) -> Vec<Option<HeldBy>> {
        self.waiting().into_iter().map(|message| message.held_by).collect()
    }

    /// Only the held message still waits, and nothing starts it. `turns`: how many started so far.
    async fn only_held_waits(&self, turns: usize) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let events = self.workbench.events(&self.id, 0).expect("events");
        assert_eq!(turn_starts(&events), turns, "the held message started");
        assert_waits(&events, &["held recall"]);
        assert_eq!(self.queue(), [("held recall".into(), true)]);
        assert_eq!(self.holders(), [Some(HeldBy::Person)]);
    }
}

/// A turn that runs until it is stopped, with three messages behind it. The person holds the middle one. Answers the
/// turns of the three.
async fn holding(s: &Setup, new: NewThread) -> (App, [String; 3]) {
    let id = s.workbench.create_thread(new).await.expect("create").id;
    wait_for(&s.workbench, &id, |e| {
        e.iter().any(|e| matches!(e.event, WbEvent::Text { .. }))
    })
    .await;
    let app = App::of(s, &s.workbench, &id);
    let first = app.send("first recall", None).await;
    let held = app.send("held recall", None).await;
    let last = app.send("last recall", None).await;
    app.hold(&held, true).await;
    (app, [first, held, last])
}

async fn stop_then_send(name: &str, delivery: Option<MessageDelivery>) {
    let s = setup_with_interrupt_grace(name, QUEUE_INTERRUPT_GRACE);
    let (app, [_, held, _]) = holding(&s, new_thread(&s.project, "slow")).await;
    app.stop_turn().await;
    app.send("new recall", delivery).await;
    let events = app.ends(4).await;
    assert_eq!(
        read(&events)[1..],
        ["new recall", "first recall", "last recall"],
        "{name}"
    );
    app.only_held_waits(4).await;

    // The hold ends, and the line had gone on: the message goes.
    app.hold(&held, false).await;
    let events = app.ends(5).await;
    assert_eq!(read(&events).last().map(String::as_str), Some("held recall"), "{name}");
    assert_waits(&events, &[]);
    assert_turns_nest(&events);
    end(s).await;
}

#[tokio::test]
async fn a_held_message_stays_when_the_person_stops_and_sends_a_new_one() {
    tokio::join!(
        stop_then_send("held-stop", None),
        stop_then_send("held-stop-wait", Some(MessageDelivery::Wait)),
        stop_then_send("held-stop-steer", Some(MessageDelivery::Steer)),
    );
}

#[tokio::test]
async fn a_held_message_stays_when_nexus_restarts_after_the_stop() {
    let s = setup_with_interrupt_grace("held-restart", QUEUE_INTERRUPT_GRACE);
    let (app, [_, held, _]) = holding(&s, new_thread(&s.project, "slow")).await;
    app.stop_turn().await;
    s.workbench.shutdown().await;
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        resume_cut_turns: true,
        ..Config::default()
    };
    let again = Workbench::new(Store::open(&s.db).expect("store"), s.host.clone(), config).expect("Nexus again");
    let app = App::of(&s, &again, &app.id);
    app.send("new recall", None).await;
    let events = app.ends(4).await;
    assert_eq!(read(&events)[1..], ["new recall", "first recall", "last recall"]);
    app.only_held_waits(4).await;

    // A rewrite holds the message until it is saved.
    let edit = QueueChange::Edit {
        text: "held again recall".into(),
        attachments: vec![],
    };
    app.change(&held, edit).await;
    let said = texts(&app.ends(5).await);
    assert!(
        said.last()
            .is_some_and(|text| text.ends_with("Heard: held again recall")),
        "{said:?}"
    );
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Nexus goes on by itself after the agent crashed. The other messages follow that turn.
#[tokio::test]
async fn a_held_message_stays_when_the_agent_crashes() {
    let s = setup_with_interrupt_grace("held-crash", QUEUE_INTERRUPT_GRACE);
    let (app, _) = holding(&s, new_thread(&s.project, "slow")).await;
    app.stop_turn().await;
    app.send("crash now", None).await;
    let events = app.ends(5).await;
    assert_eq!(
        turn_ends(&events)[1..3],
        [TurnStatus::Interrupted, TurnStatus::Completed]
    );
    assert!(
        read(&events).ends_with(&["first recall".into(), "last recall".into()]),
        "{:?}",
        read(&events)
    );
    app.only_held_waits(5).await;
    end(s).await;
}

/// The turn fails at the plan's limit, and Nexus goes on at the reset.
#[tokio::test]
async fn a_held_message_stays_at_a_usage_limit_until_send_now() {
    let s = setup_with_interrupt_grace("held-limit", QUEUE_INTERRUPT_GRACE);
    let resets = nexus_workbench::now_ms() / 1000 + 3600;
    let resets_at = ("FAKE_CLAUDE_RESETS_AT".into(), resets.to_string());
    s.host.extra.lock().expect("extra").extend([resets_at]);
    let mut new = new_thread(&s.project, "slow");
    new.via = Via::Subscription;
    let (app, [_, held, _]) = holding(&s, new).await;
    assert_eq!(app.holders(), [None, Some(HeldBy::Person), None]);
    app.stop_turn().await;
    app.send("hitlimit now", None).await;
    app.ends(2).await;
    until_idle(&s.workbench, &app.id).await;
    let all = ["first recall", "held recall", "last recall"].map(|text| (text.to_owned(), true));
    assert_eq!(app.queue(), all, "a failed turn stops the line");
    let [person, engine] = [HeldBy::Person, HeldBy::Engine].map(Some);
    assert_eq!(app.holders(), [engine.clone(), person, engine]);

    s.workbench.continue_at_resets((resets + 3600) * 1000).await;
    let events = app.ends(5).await;
    assert!(
        read(&events).ends_with(&["first recall".into(), "last recall".into()]),
        "{:?}",
        read(&events)
    );
    app.only_held_waits(5).await;

    app.change(&held, QueueChange::SendNow).await;
    let events = app.ends(6).await;
    assert_eq!(read(&events).last().map(String::as_str), Some("held recall"));
    assert_waits(&events, &[]);
    end(s).await;
}

/// The others go past it, so it has its own place among them: an app shows it there, and moves go around it.
#[tokio::test]
async fn a_held_message_keeps_its_place_in_the_line() {
    let s = setup_with_interrupt_grace("held-place", QUEUE_INTERRUPT_GRACE);
    let (app, [first, held, last]) = holding(&s, new_thread(&s.project, "slow")).await;
    app.stop_turn().await;
    app.send("relay", None).await;
    until("the new turn", || {
        turn_starts(&s.workbench.events(&app.id, 0).expect("events")) == 2
    })
    .await;
    let line = |words: [(&str, bool); 3]| words.map(|(text, held)| (text.to_owned(), held)).to_vec();
    let [a, h, b] = [("first recall", false), ("held recall", true), ("last recall", false)];
    assert_eq!(app.queue(), line([a, h, b]));
    for (message, position, now) in [
        (&last, 1, [b, a, h]),
        (&held, 1, [h, b, a]),
        (&first, 1, [a, h, b]),
        (&first, 3, [h, b, a]),
        (&first, 2, [h, a, b]),
    ] {
        app.change(message, QueueChange::Move { position }).await;
        assert_eq!(app.queue(), line(now));
    }

    app.hold(&held, false).await;
    assert_eq!(app.queue(), line([("held recall", false), a, b]));
    finish_relay_turn(&s);
    let events = app.ends(5).await;
    assert!(
        read(&events).ends_with(&["held recall".into(), "first recall".into(), "last recall".into()]),
        "{:?}",
        read(&events)
    );
    assert_waits(&events, &[]);
    assert_turns_nest(&events);
    end(s).await;
}
