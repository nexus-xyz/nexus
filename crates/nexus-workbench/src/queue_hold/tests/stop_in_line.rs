//! A Stop while messages are in line for the agent and the last turn's checkpoint is still written. The agent has
//! nothing of them, so they wait for the person.

use super::one_owner::{listen, until};
use super::turn_rules::{now, queue, working};
use super::*;
use crate::event::StoredEvent;
use crate::steered_notices::TurnCause;
use crate::turn_results::message_turn_id;
use crate::turn_state::TurnState;

type Written = tokio::sync::watch::Sender<bool>;

/// From now on what is lined up waits, as while a turn's checkpoint is written.
fn hold_the_line(live: &Live) -> Written {
    let (written, checkpoint) = tokio::sync::watch::channel(false);
    live.state().checkpoint = Some(checkpoint);
    written
}

/// Sends `text` as the person does from the message box, and answers its number.
async fn send(workbench: &Workbench, text: &str) -> i64 {
    workbench.send("t", text).await.expect("send a message");
    workbench.store().last_event_seq("t").expect("events")
}

/// The number of the person's message `text`.
fn number(workbench: &Workbench, text: &str) -> i64 {
    let events = workbench.events("t", 0).expect("events");
    events
        .iter()
        .find(|stored| matches!(&stored.event, WbEvent::User { text: words, .. } if words == text))
        .expect("the message")
        .seq
}

fn open_turns(workbench: &Workbench) -> i64 {
    let events = workbench.events("t", 0).expect("events");
    let change = |stored: &StoredEvent| match stored.event {
        WbEvent::TurnStart { .. } => 1,
        WbEvent::TurnEnd { .. } => -1,
        _ => 0,
    };
    events.iter().map(change).sum()
}

/// The words of the messages that wait, in the order that Resume sends them.
fn waiting(workbench: &Workbench, live: &Live) -> Vec<String> {
    let events = workbench.events("t", 0).expect("events");
    let rows: Vec<_> = events.iter().map(|e| (e.seq, e.at, e.event.clone())).collect();
    let shown: Vec<_> = crate::queued_delivery::Queue::of(&rows).waiting;
    let kept = workbench.kept("t", Some(&live.state())).expect("the kept messages");
    let kept: Vec<_> = kept.iter().map(|kept| kept.seq).collect();
    assert_eq!(
        shown.iter().map(|(seq, _)| *seq).collect::<Vec<_>>(),
        kept,
        "shown as kept"
    );
    shown.into_iter().map(|(_, text)| text).collect()
}

/// The person sends `steered` into a turn that is just ending, with `queued` behind it, and presses Stop while the
/// checkpoint is written. The agent had "read" before. Nothing goes until the person goes on, and then all of it does.
async fn stop_as_the_turn_ends(steered: &[&str], queued: &[&str]) {
    let (workbench, live) = working().await;
    let heard = listen(&live);
    send(&workbench, "read").await;
    let written = hold_the_line(&live);
    for text in steered {
        send(&workbench, text).await;
    }
    for text in queued {
        queue(&workbench, &live, text).await;
    }
    workbench.handle("t", &live, result()).expect("the turn ends");
    assert_eq!(live.state().unsent.len(), steered.len() + queued.len().min(1));

    workbench.interrupt("t").expect("stop");
    let all: Vec<&str> = steered.iter().chain(queued).copied().collect();
    assert_eq!(waiting(&workbench, &live), all);
    assert_eq!(now(&live), (TurnState::Idle, vec![]));
    for text in &all {
        let turn = workbench
            .reader()
            .turn_start("t", &message_turn_id("t", number(&workbench, text)), 0);
        let began = turn.expect("the log").is_some();
        assert_eq!(
            began,
            queued.first() == Some(text),
            "only the queued one had begun its turn"
        );
    }
    // The task that waited for the checkpoint wakes, and finds nothing of its own.
    written.send(true).expect("the checkpoint is waited for");
    until("the line keeps its owner", || Arc::strong_count(&live) == 2).await;
    assert_eq!(*heard.lock().expect("notes"), ["read"]);
    assert_eq!(open_turns(&workbench), 0, "every turn that began has its end");

    workbench.queue_steer("t", number(&workbench, all[0])).expect("resume");
    for (at, text) in all.iter().enumerate() {
        until("the next message does not go", || {
            heard.lock().expect("notes").len() == at + 2
        })
        .await;
        assert_eq!(heard.lock().expect("notes").last().map(String::as_str), Some(*text));
        workbench.handle("t", &live, result()).expect("its turn ends");
    }
    assert!(waiting(&workbench, &live).is_empty());
}

#[tokio::test]
async fn a_message_sent_into_a_turn_that_was_ending_waits_after_a_stop() {
    stop_as_the_turn_ends(&["late"], &[]).await;
}

#[tokio::test]
async fn several_messages_in_line_wait_after_a_stop_in_their_order() {
    stop_as_the_turn_ends(&["late", "later"], &["behind", "last"]).await;
}

/// The agent is idle, so the message begins its own turn at once. That is no reason to give it to the agent.
#[tokio::test]
async fn a_message_that_began_its_turn_waits_after_a_stop() {
    let (workbench, live) = working().await;
    let heard = listen(&live);
    workbench.handle("t", &live, result()).expect("the turn ends");
    let written = hold_the_line(&live);
    send(&workbench, "next").await;
    assert_eq!(now(&live).0, TurnState::Sending);

    workbench.interrupt("t").expect("stop");
    assert_eq!(waiting(&workbench, &live), ["next"]);
    written.send(true).expect("the checkpoint is waited for");
    until("the line keeps its owner", || Arc::strong_count(&live) == 2).await;
    assert!(heard.lock().expect("notes").is_empty());
    assert_eq!(now(&live), (TurnState::Idle, vec![]));
}

/// The sender looked at the message, and the Stop comes before it gives the message a turn of its own.
#[tokio::test]
async fn a_stop_wins_from_a_message_that_is_about_to_get_its_own_turn() {
    let (workbench, live) = working().await;
    let written = hold_the_line(&live);
    send(&workbench, "late").await;
    workbench.handle("t", &live, result()).expect("the turn ends");
    let input = live.state().unsent.front().cloned().expect("the message in line");

    workbench.interrupt("t").expect("stop");
    let handed = workbench.start_late_steer("t", &live, input);
    assert!(
        matches!(handed, crate::line_owner::HandOver::Given(Ok(()))),
        "the line goes on"
    );
    assert_eq!(waiting(&workbench, &live), ["late"]);
    assert_eq!(now(&live), (TurnState::Idle, vec![]));
    drop(written);
}

/// Nexus's notice has a turn behind the message that the Stop takes out. The line does not stay paused for it.
#[tokio::test]
async fn a_notice_behind_a_stopped_message_does_not_hold_the_line() {
    let (workbench, live) = working().await;
    let heard = listen(&live);
    workbench.handle("t", &live, result()).expect("the turn ends");
    let written = hold_the_line(&live);
    send(&workbench, "next").await;
    let notice = Some(user_input("notice"));
    let cause = TurnCause::QueuedNotice("notice");
    let taken = workbench.begin_turn_if("t", &live, true, notice, None, false, |_| true, cause);
    assert_eq!(taken, Ok(true));

    workbench.interrupt("t").expect("stop");
    written.send(true).expect("the checkpoint is waited for");
    until("the notice does not go", || heard.lock().expect("notes").len() == 1).await;
    workbench.handle("t", &live, result()).expect("its turn ends");
    assert_eq!(waiting(&workbench, &live), ["next"]);
    assert_eq!(now(&live), (TurnState::Idle, vec![]));
}

/// Nexus goes on by itself in a session without an agent, and the person presses Stop: `at_once`, or as the log says
/// that Nexus goes on. What Nexus did, and the rows it wrote.
async fn stop_before_nexus_goes_on(at_once: bool) -> (Result<()>, Vec<WbEvent>) {
    let host = Arc::new(Quiet::default());
    let (workbench, _) = fixture_with(Store::in_memory().expect("store"), host.clone());
    workbench.inner.live.lock().expect("live registry").clear();
    let stops = next_login_line::stops(&workbench, "t");
    let stopped = workbench.clone();
    let stop = move || stopped.interrupt("t").expect("stop");
    if at_once {
        stop();
    } else {
        // As soon as the sender waits: the row is written under the store's lock, and a checkpoint comes after it.
        *host.at_a_notice.lock().expect("notice hook") = Some(Box::new(move || {
            nexus_task::spawn(async move { stop() });
        }));
    }
    let row = crate::ByNexus::Notice(Box::new(WbEvent::notice("Nexus goes on.")));
    let went = workbench.continue_by_nexus("t", row, stops).await;
    assert!(workbench.live("t").is_none(), "no agent starts");
    let events = workbench.events("t", 0).expect("events");
    (went, events.into_iter().map(|stored| stored.event).collect())
}

#[tokio::test]
async fn a_stop_holds_the_continue_of_nexus_while_its_agent_is_prepared() {
    let (went, rows) = stop_before_nexus_goes_on(false).await;
    assert_eq!(went, Err(next_login_line::HELD.to_string()));
    assert_eq!(rows, [WbEvent::notice("Nexus goes on.")], "no turn, no error");
}

#[tokio::test]
async fn after_a_stop_the_log_does_not_say_that_nexus_goes_on() {
    let (went, rows) = stop_before_nexus_goes_on(true).await;
    assert_eq!((went, rows), (Err(next_login_line::HELD.to_string()), vec![]));
}

/// Its input ends with the Stop, and Gateway sends the next one. Kept, it would wait for a person who never comes.
#[tokio::test]
async fn a_stop_keeps_no_input_of_a_bot() {
    let (workbench, _) = fixture();
    workbench.inner.live.lock().expect("live registry").clear();
    workbench.set_gateway_owner("t").expect("a bot's session");
    let gate = crate::Reverting::hold(&workbench, "t").expect("the preparation waits");
    let sender = workbench.clone();
    let gateway = crate::gateway_owned::Origin::Gateway;
    let sent = crate::gateway_owned::scoped(gateway, async move { sender.send("t", "input").await });
    let sent = nexus_task::spawn(sent);
    tokio::task::yield_now().await;
    workbench.stop("t").expect("stop");
    drop(gate);
    let _ = sent.await.expect("the send ends");
    assert!(number(&workbench, "input") > 0, "Gateway's input is in the log");
    assert_eq!(workbench.kept("t", None).expect("the kept messages"), []);
}
