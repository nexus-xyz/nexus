//! What the flags of a real run stand for (`turn_state`), step by step.

use super::*;
use crate::steered_notices::{NoticeKind, TurnCause};
use crate::turn_state::{Broken, Facts, TurnState, broken_rules, turn_state};

fn now(live: &Live) -> (TurnState, Vec<Broken>) {
    let facts = Facts::of(&live.state());
    (turn_state(&facts), broken_rules(&facts))
}

/// A run at work on one turn, whose input takes messages only behind that turn.
pub(super) async fn working() -> (Workbench, Arc<Live>) {
    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    workbench
        .begin_turn("t", &live, false, None, true, TurnCause::Ordinary)
        .expect("start a turn");
    (workbench, live)
}

/// Queues `text`, and answers its number.
pub(super) async fn queue(workbench: &Workbench, live: &Live, text: &str) -> i64 {
    workbench.queue("t", text).await.expect("queue a message");
    let seq = live.state().turns.back().and_then(|turn| turn.seq);
    seq.expect("the message has a number")
}

/// A notice from Nexus that the agent has not read: it may still open a turn, so the queue waits for it.
fn hold_for_a_notice(live: &Live) {
    let mut state = live.state();
    let turn = state.turns.front().map(|turn| turn.id.clone());
    state
        .steered_notices
        .push("notice".into(), NoticeKind::Other, None, turn, Instant::now());
}

#[tokio::test]
async fn a_queued_message_goes_through_its_states_and_breaks_no_rule() {
    let (workbench, live) = working().await;
    assert_eq!(now(&live), (TurnState::Working, vec![]));
    let first = queue(&workbench, &live, "first").await;
    queue(&workbench, &live, "second").await;
    workbench.queue_hold("t", first, true).expect("rewrite the first");
    assert_eq!(now(&live), (TurnState::Working, vec![]));
    workbench.handle("t", &live, result()).expect("the turn ends");
    assert_eq!(now(&live), (TurnState::Paused, vec![]));
    let (written, checkpoint) = tokio::sync::watch::channel(false);
    live.state().checkpoint = Some(checkpoint);
    workbench.queue_edit("t", first, "again").expect("save the rewrite");
    assert_eq!(now(&live), (TurnState::Sending, vec![]));
    written.send(true).expect("the checkpoint is waited for");
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while now(&live).0 == TurnState::Sending {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the message goes out");
    assert_eq!(now(&live), (TurnState::Working, vec![]));
    live.state().stop = Some(StopReason::Stop);
    assert_eq!(now(&live), (TurnState::Stopping, vec![]));
    workbench.finish("t", &live, (0, None), Instant::now()).await;
    assert_eq!(now(&live), (TurnState::Ended, vec![]));
}

/// The person takes back the only message, while it waits for a notice's turn. The pause outlives the message until the
/// notice is read or its wait ends.
#[tokio::test]
async fn taking_back_the_last_message_a_notice_holds_leaves_an_empty_pause() {
    let (workbench, live) = working().await;
    hold_for_a_notice(&live);
    let seq = queue(&workbench, &live, "wait").await;
    workbench.handle("t", &live, result()).expect("the turn ends");
    assert_eq!(now(&live), (TurnState::Paused, vec![]));
    workbench.queue_cancel("t", seq).expect("take it back");
    assert_eq!(now(&live), (TurnState::Idle, vec![Broken::PausedWithNothing]));
    live.state().steered_notices = Default::default();
    workbench.resume_queue("t", &live, false).expect("the wait ends");
    assert_eq!(now(&live), (TurnState::Idle, vec![]));
}
