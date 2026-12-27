//! One call says when a message reaches the agent: `delivery` of `sendSessionMessage`, over real runs of the stand-ins.

use nexus_protocol::args::{
    ChangeQueuedMessageArgs, GetTurnArgs, MessageDelivery, QueueChange, SendSessionMessageAnswer,
    SendSessionMessageArgs,
};
use nexus_protocol::hello::Limits as ProtocolLimits;
use nexus_protocol::turns::{Turn, TurnState};
use nexus_workbench::event::{SessionAgent, StoredEvent, TurnStatus, Via, WbEvent};
use nexus_workbench::queued_delivery::Queue;
use nexus_workbench::session_commands::Refusal;
use nexus_workbench::{NewThread, api::Api};

use crate::support::*;

const STEER: Option<MessageDelivery> = Some(MessageDelivery::Steer);
const WAIT: Option<MessageDelivery> = Some(MessageDelivery::Wait);

struct Run {
    s: Setup,
    api: Api,
    id: String,
}

impl Run {
    /// A session whose first turn works on `prompt`.
    async fn at_work(name: &str, agent: SessionAgent, prompt: &str, extra: &[(&str, &str)]) -> Run {
        let s = setup(name, Default::default());
        let extra = extra.iter().map(|(name, value)| (name.to_string(), value.to_string()));
        s.host.extra.lock().expect("extra").extend(extra);
        let new = NewThread {
            agent,
            via: if agent == SessionAgent::Antigravity {
                Via::Subscription
            } else {
                Via::Nexus
            },
            orchestration: false,
            ..new_root(&s.project, prompt)
        };
        let id = s
            .workbench
            .create_thread(new)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .id;
        let api = crate::api::api_for(s.workbench.clone(), s.root.clone());
        let run = Run { s, api, id };
        let works = |e: &StoredEvent| {
            matches!(
                e.event,
                WbEvent::Text { .. } | WbEvent::Tool { .. } | WbEvent::Approval { .. }
            )
        };
        run.until(|events| events.iter().any(works)).await;
        run
    }

    async fn send(&self, text: &str, delivery: Option<MessageDelivery>) -> SendSessionMessageAnswer {
        self.call(text, delivery).await.unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// Sends `text`, which is its own idempotency key.
    async fn call(&self, text: &str, delivery: Option<MessageDelivery>) -> Result<SendSessionMessageAnswer, Refusal> {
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
        self.api.send_session_message(&args).await
    }

    async fn turn(&self, turn: &str) -> Turn {
        let args = GetTurnArgs {
            session: self.id.clone(),
            turn: turn.into(),
            offset: None,
            wait_ms: None,
        };
        let turn = self.s.workbench.turn(&args, &ProtocolLimits::default()).await;
        turn.unwrap_or_else(|e| panic!("{e:?}"))
    }

    async fn until(&self, done: impl Fn(&[StoredEvent]) -> bool) -> Vec<StoredEvent> {
        wait_for(&self.s.workbench, &self.id, done).await
    }

    fn events(&self) -> Vec<StoredEvent> {
        self.s.workbench.events(&self.id, 0).expect("events")
    }

    async fn end(self) {
        self.s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

fn starts(events: &[StoredEvent]) -> usize {
    let starts = events.iter().filter(|e| matches!(e.event, WbEvent::TurnStart { .. }));
    starts.count()
}

/// The messages that wait, the next one first.
fn waiting(events: &[StoredEvent]) -> Vec<String> {
    let rows: Vec<_> = events.iter().map(|e| (e.seq, e.at, e.event.clone())).collect();
    Queue::of(&rows).waiting.into_iter().map(|(_, text)| text).collect()
}

/// The person's messages that the agent read, in the order it read them.
fn read(events: &[StoredEvent]) -> Vec<String> {
    let words = |seq: i64| {
        events.iter().find_map(|e| match &e.event {
            WbEvent::User { text, .. } if e.seq == seq => Some(text.clone()),
            _ => None,
        })
    };
    let seqs = events.iter().filter_map(|e| match e.event {
        WbEvent::Read { seq } => Some(seq),
        _ => None,
    });
    seqs.filter_map(words).collect()
}

fn sent(events: &[StoredEvent], text: &str) -> usize {
    users(events).iter().filter(|(words, _)| words == text).count()
}

#[tokio::test]
async fn a_steered_message_joins_the_running_turn_in_one_call() {
    for (name, agent) in [("claude", SessionAgent::Claude), ("codex", SessionAgent::Codex)] {
        let run = Run::at_work(&format!("delivery-steer-{name}"), agent, "queue-probe", &[]).await;
        let answer = run.send("only the slow ones", STEER).await;
        assert_eq!((answer.queued, answer.position), (false, None), "{name}");
        assert!(waiting(&run.events()).is_empty(), "{name}: it never shows in the queue");
        let events = run
            .until(|events| read(events).contains(&"only the slow ones".into()))
            .await;
        assert_eq!((starts(&events), turn_ends(&events).len()), (1, 0), "{name}");
        // Its turn is the one that it joined.
        assert_eq!(run.turn(&answer.turn).await.state, TurnState::Running, "{name}");

        // The same key again sends nothing, and has the same answer.
        assert_eq!(run.send("only the slow ones", STEER).await, answer, "{name}");
        assert_eq!(sent(&run.events(), "only the slow ones"), 1, "{name}");
        run.s.workbench.interrupt(&run.id).expect("stop");
        run.until(|events| turn_ends(events).len() == 1).await;
        assert_eq!(run.turn(&answer.turn).await.state, TurnState::Interrupted, "{name}");
        run.end().await;
    }
}

#[tokio::test]
async fn a_message_waits_with_wait_and_without_a_word() {
    let run = Run::at_work("delivery-wait", SessionAgent::Claude, "queue-probe", &[]).await;
    let first = run.send("first", WAIT).await;
    let second = run.send("second", None).await;
    assert_eq!((first.queued, first.position), (true, Some(1)));
    assert_eq!((second.queued, second.position), (true, Some(2)));
    // A steer goes past them into the turn, and they wait on.
    assert!(!run.send("now", STEER).await.queued);
    let events = run.until(|events| read(events).contains(&"now".into())).await;
    assert_eq!(waiting(&events), ["first", "second"]);
    assert_eq!(starts(&events), 1);
    run.end().await;
}

#[tokio::test]
async fn a_steered_message_starts_a_turn_when_none_runs() {
    let run = Run::at_work("delivery-idle", SessionAgent::Claude, "hello", &[]).await;
    run.until(|events| turn_ends(events).len() == 1).await;
    until("the session is idle", || {
        thread(&run.s.workbench, &run.id).status == nexus_workbench::event::ThreadStatus::Idle
    })
    .await;
    let answer = run.send("go on", STEER).await;
    assert!(!answer.queued);
    let events = run.until(|events| turn_ends(events).len() == 2).await;
    assert_eq!(starts(&events), 2);
    assert_eq!(run.turn(&answer.turn).await.state, TurnState::Done);
    run.end().await;
}

/// The turn ends between the call and the agent's next step: the agent has no step left, or refuses the message. It
/// runs once, as the next turn, before the message that waited already.
#[tokio::test]
async fn a_steered_message_runs_next_when_the_turn_ends_in_between() {
    for (name, agent, prompt, extra) in [
        ("claude", SessionAgent::Claude, "slow nostep", vec![]),
        (
            "codex",
            SessionAgent::Codex,
            "queue-probe",
            vec![("FAKE_CODEX_REJECT_STEER", "1")],
        ),
    ] {
        let run = Run::at_work(&format!("delivery-ends-{name}"), agent, prompt, &extra).await;
        assert!(run.send("after that", WAIT).await.queued, "{name}");
        let answer = run.send("only the quick ones", STEER).await;
        let events = run.until(|events| turn_ends(events).len() == 3).await;
        assert_eq!(turn_ends(&events), [TurnStatus::Completed; 3], "{name}");
        assert_eq!(sent(&events, "only the quick ones"), 1, "{name}");
        assert_eq!(read(&events)[1..], ["only the quick ones", "after that"], "{name}");
        assert_eq!(run.turn(&answer.turn).await.state, TurnState::Done, "{name}");
        run.end().await;
    }
}

/// These agents take no message of the person's in the middle of a turn. It waits in the queue, where the person can
/// still change it, and the answer says so.
#[tokio::test]
async fn a_steered_message_waits_with_an_agent_that_cannot_take_it() {
    for (name, agent, prompt) in [
        ("nexus", SessionAgent::Nexus, "tool"),
        ("acp", SessionAgent::Antigravity, "please run ls"),
    ] {
        let ask = [("FAKE_NEXUS_ASK", "1")];
        let run = Run::at_work(&format!("delivery-cannot-{name}"), agent, prompt, &ask).await;
        let answer = run.send("change the plan", STEER).await;
        assert_eq!((answer.queued, answer.position), (true, Some(1)), "{name}");
        assert_eq!(waiting(&run.events()), ["change the plan"], "{name}");
        assert_eq!(run.turn(&answer.turn).await.state, TurnState::Queued, "{name}");
        run.end().await;
    }
}

/// The person sends one message into the turn and presses Send now on another. Such an agent takes neither, so both stay
/// in the queue, and a Stop holds them.
#[tokio::test]
async fn a_stop_holds_what_was_sent_now_to_an_agent_that_cannot_take_it() {
    for (name, agent, prompt) in [
        ("nexus", SessionAgent::Nexus, "tool"),
        ("acp", SessionAgent::Antigravity, "please run ls"),
    ] {
        let ask = [("FAKE_NEXUS_ASK", "1")];
        let run = Run::at_work(&format!("delivery-stop-{name}"), agent, prompt, &ask).await;
        run.s.workbench.send(&run.id, "into the turn").await.expect("send");
        let message = run.send("now", None).await.turn;
        let change = ChangeQueuedMessageArgs {
            session: run.id.clone(),
            message,
            change: QueueChange::SendNow,
            idempotency_key: "send now".into(),
        };
        run.api.change_queued_message(change).await.expect("send now");
        assert_eq!(waiting(&run.events()), ["now", "into the turn"], "{name}");

        run.s.workbench.interrupt(&run.id).expect("stop");
        run.until(|events| turn_ends(events).len() == 1).await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let events = run.events();
        assert_eq!(starts(&events), 1, "{name}: nothing starts by itself");
        assert_eq!(waiting(&events), ["now", "into the turn"], "{name}");
        run.end().await;
    }
}

/// After a stop, the waiting messages wait for the person. Their new message goes first, steered or not, and they follow.
#[tokio::test]
async fn a_steered_message_after_a_stop_goes_first_and_lets_the_others_follow() {
    let run = Run::at_work("delivery-stop", SessionAgent::Claude, "slow", &[]).await;
    run.send("first recall", None).await;
    run.s.workbench.interrupt(&run.id).expect("stop");
    run.until(|events| turn_ends(events).len() == 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let events = run.events();
    assert_eq!(
        (starts(&events), waiting(&events).len()),
        (1, 1),
        "it waits for the person"
    );

    run.send("go on", STEER).await;
    let events = run.until(|events| turn_ends(events).len() == 3).await;
    assert_eq!(read(&events)[1..], ["go on", "first recall"]);
    run.end().await;
}

/// A notice of Nexus's is on its way into the turn, and holds the person's message back. The message joins the turn once
/// the agent read the notice.
#[tokio::test]
async fn a_steered_message_joins_the_turn_after_the_notice_before_it() {
    let run = Run::at_work("delivery-notice", SessionAgent::Claude, "queue-probe", &[]).await;
    run.s
        .workbench
        .steer_notice(&run.id, "Your command finished.")
        .expect("notice");
    run.send("only the slow ones", STEER).await;
    let events = run
        .until(|events| read(events).contains(&"only the slow ones".into()))
        .await;
    assert_eq!((starts(&events), turn_ends(&events).len()), (1, 0));
    run.end().await;
}

#[tokio::test]
async fn a_word_that_the_engine_does_not_know_sends_nothing() {
    let run = Run::at_work("delivery-unknown", SessionAgent::Claude, "queue-probe", &[]).await;
    let refused = run.call("later", Some(MessageDelivery::Other("tomorrow".into()))).await;
    assert!(matches!(refused, Err(Refusal::Argument("delivery", _))), "{refused:?}");
    assert_eq!(sent(&run.events(), "later"), 0);
    run.end().await;
}
