//! A message lined up for the agent reaches it once, whatever the person does while it waits (`line_owner`).

use std::time::Duration;

use super::turn_rules::{queue, working};
use super::*;
use crate::TurnPhase;

/// How long the agent takes over the first message: time for a second sender, if there is one, to reach for the same.
const SLOW: Duration = Duration::from_millis(300);
const LIMIT: Duration = Duration::from_secs(20);

/// An agent that notes what it is given.
struct Notes(Arc<Mutex<Vec<String>>>);

impl Protocol for Notes {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }

    fn say_with_seq(&mut self, say: Say, _seq: Option<i64>) -> Vec<Out> {
        if let Say::User { text, .. } | Say::Steer { text, .. } = say {
            let first = {
                let mut heard = self.0.lock().expect("notes");
                heard.push(text);
                heard.len() == 1
            };
            if first {
                std::thread::sleep(SLOW);
            }
        }
        vec![]
    }

    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

pub(super) fn listen(live: &Live) -> Arc<Mutex<Vec<String>>> {
    let heard = Arc::default();
    *live.protocol() = Box::new(Notes(Arc::clone(&heard)));
    heard
}

pub(super) async fn until(what: &str, mut done: impl FnMut() -> bool) {
    tokio::time::timeout(LIMIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"));
}

/// How the person goes on after the Stop.
enum GoOn {
    Resume,
    NewMessage,
    /// Resume, then Send now on the message behind.
    ResumeAndSendNow,
}

/// What the agent is given when the person presses Stop as the first of two queued messages begins its turn, and goes
/// on while the engine still writes the checkpoint of the turn before.
async fn given_after_a_stop(go_on: GoOn) -> Vec<String> {
    let (workbench, live) = working().await;
    let heard = listen(&live);
    let first = queue(&workbench, &live, "first").await;
    let second = queue(&workbench, &live, "second").await;

    // The turn ends on a runtime that nobody drives yet: its checkpoint is not written, and its task waits.
    let still = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    {
        let _still = still.enter();
        workbench.handle("t", &live, result()).expect("the turn ends");
    }
    assert_eq!(live.state().turns.front().and_then(|turn| turn.seq), Some(first));
    workbench.interrupt("t").expect("stop");
    assert!(live.state().turns.is_empty(), "the message waits again");

    if matches!(go_on, GoOn::NewMessage) {
        workbench.send("t", "new").await.expect("a new message");
    } else {
        workbench.queue_steer("t", first).expect("resume");
    }
    until("the person's message has no turn", || {
        let state = live.state();
        state.releasing && !state.unsent.is_empty()
    })
    .await;
    if matches!(go_on, GoOn::ResumeAndSendNow) {
        workbench.queue_steer("t", second).expect("send the second now");
    }
    assert!(heard.lock().expect("notes").is_empty(), "the checkpoint holds it back");

    // The checkpoint is written. A second sender would wait for the agent to be done with the first message.
    let drive = std::thread::spawn(move || still.block_on(async { tokio::time::sleep(SLOW * 3).await }));
    until("the line is not sent", || {
        let state = live.state();
        let begun = state.turns.front().is_some_and(|turn| turn.phase == TurnPhase::Active);
        begun && state.unsent.is_empty()
    })
    .await;
    until("the runtime does not end", || drive.is_finished()).await;
    drive.join().expect("the runtime ends");
    heard.lock().expect("notes").clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_message_resumed_before_the_checkpoint_reaches_the_agent_once() {
    assert_eq!(given_after_a_stop(GoOn::Resume).await, ["first"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_message_before_the_checkpoint_reaches_the_agent_once() {
    assert_eq!(given_after_a_stop(GoOn::NewMessage).await, ["new"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_message_behind_a_resumed_one_is_neither_lost_nor_said_twice() {
    assert_eq!(given_after_a_stop(GoOn::ResumeAndSendNow).await, ["first", "second"]);
}

/// The person sent a queued message into the turn, and the turn ended before the agent got it: the message needs a turn
/// of its own. The answer: the message's number, and the end of the wait it is in.
async fn late_send_now(workbench: &Workbench, live: &Arc<Live>) -> (i64, tokio::sync::watch::Sender<bool>) {
    let (written, checkpoint) = tokio::sync::watch::channel(false);
    let seq = queue(workbench, live, "late").await;
    live.state().checkpoint = Some(checkpoint);
    workbench.queue_steer("t", seq).expect("send now");
    live.state().turns.front_mut().expect("the turn under way").phase = TurnPhase::ResultReady;
    (seq, written)
}

/// An app that wants to update lets no new message in. This one was in already.
#[tokio::test]
async fn a_late_send_now_gets_its_turn_while_an_update_waits() {
    let (workbench, live) = working().await;
    let (seq, written) = late_send_now(&workbench, &live).await;
    workbench
        .inner
        .update_restart
        .store(true, std::sync::atomic::Ordering::SeqCst);
    written.send(true).expect("the checkpoint is waited for");
    until("the line is not sent", || live.state().unsent.is_empty()).await;
    let state = live.state();
    let turns: Vec<_> = state.turns.iter().filter_map(|turn| turn.seq).collect();
    assert_eq!(turns, [seq]);
}

/// Its turn could not begin: the message is first in line again, once, and goes with the next one.
#[tokio::test]
async fn a_message_whose_turn_cannot_begin_stays_first_in_line() {
    let temp = tempfile::tempdir().expect("test directory");
    let path = temp.path().join("line.sqlite");
    let (workbench, live) = fixture_with(Store::open(&path).expect("store"), Arc::new(Quiet::default()));
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    workbench
        .begin_turn(
            "t",
            &live,
            false,
            None,
            true,
            crate::steered_notices::TurnCause::Ordinary,
        )
        .expect("start a turn");
    let heard = listen(&live);
    let (seq, written) = late_send_now(&workbench, &live).await;
    let db = rusqlite::Connection::open(&path).expect("test connection");
    db.execute_batch("ALTER TABLE queued_turns RENAME TO hidden")
        .expect("hide the queue");
    let line = |live: &Live| live.state().unsent.iter().map(|input| input.seq).collect::<Vec<_>>();

    written.send(true).expect("the checkpoint is waited for");
    until("the line keeps its owner", || Arc::strong_count(&live) == 2).await;
    assert_eq!(line(&live), [Some(seq)]);
    assert_eq!(live.state().turns.len(), 1, "only the turn that ended");

    db.execute_batch("ALTER TABLE hidden RENAME TO queued_turns")
        .expect("show the queue");
    let next = queue(&workbench, &live, "next").await;
    live.state().turns.front_mut().expect("the turn under way").phase = TurnPhase::Active;
    workbench.queue_steer("t", next).expect("send the next now");
    assert!(line(&live).is_empty());
    assert_eq!(*heard.lock().expect("notes"), ["late", "next"]);
}
