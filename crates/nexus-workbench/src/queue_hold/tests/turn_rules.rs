//! What the flags of a real run stand for (`turn_state`), step by step.

use super::*;
use crate::steered_notices::{NoticeKind, TurnCause};
use crate::turn_state::{Broken, Facts, TurnState, broken_rules, turn_state};

pub(super) fn now(live: &Live) -> (TurnState, Vec<Broken>) {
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

/// A session at work whose person picked another login, with "later" behind the turn, which then ends: the agent leaves
/// for the new login.
async fn leaving_for_a_new_login() -> (Workbench, Arc<Live>, i64) {
    let (workbench, live) = working().await;
    let later = queue(&workbench, &live, "later").await;
    live.state().login.picked = true;
    workbench.handle("t", &live, result()).expect("the turn ends");
    assert_eq!(live.state().stop, Some(StopReason::Move), "it leaves for the new login");
    (workbench, live, later)
}

/// The old agent ended: its messages are kept, as `finish` does.
fn ended(workbench: &Workbench, live: &Live) {
    let (reason, turns) = {
        let mut state = live.state();
        (state.stop, state.turns.drain(..).collect::<Vec<_>>())
    };
    next_login_line::leave(workbench, "t", live, reason, &turns);
    let seqs: Vec<i64> = turns.iter().filter_map(|turn| turn.seq).collect();
    workbench.keep("t", &seqs).expect("they are kept");
}

fn next(workbench: &Workbench) -> Option<i64> {
    next_login_line::waits(workbench, "t").map(|next| next.seq)
}

#[tokio::test]
async fn the_next_agent_takes_what_waited_when_the_login_changed() {
    let (workbench, live, later) = leaving_for_a_new_login().await;
    ended(&workbench, &live);
    assert_eq!(next(&workbench), Some(later));
}

/// Both Stops, while the old agent closes, and after it ended but before the message went.
#[tokio::test]
async fn a_stop_between_two_agents_starts_nothing() {
    let stops = [Workbench::stop, Workbench::interrupt];
    for (at, stop) in stops.into_iter().enumerate() {
        for closing in [true, false] {
            let (workbench, live, later) = leaving_for_a_new_login().await;
            if closing {
                stop(&workbench, "t").expect("the person's Stop");
                ended(&workbench, &live);
            } else {
                ended(&workbench, &live);
                let on_its_way = next_login_line::waits(&workbench, "t").expect("it is about to go");
                workbench.inner.live.lock().expect("the runs").clear();
                stop(&workbench, "t").expect("the person's Stop");
                assert!(
                    !next_login_line::goes(&workbench, "t", on_its_way),
                    "{at}: the last look finds the Stop"
                );
            }
            assert_eq!(next(&workbench), None, "{at}, closing: {closing}");
            let kept = workbench.kept("t", None).expect("what waits");
            assert_eq!(
                kept.iter().map(|kept| kept.seq).collect::<Vec<_>>(),
                [later],
                "it waits for the person"
            );
        }
    }
}

/// The person starts to rewrite the message while the old agent closes, or after: the old words never go.
#[tokio::test]
async fn a_message_rewritten_between_two_agents_waits_for_its_new_words() {
    for closing in [true, false] {
        let (workbench, live, later) = leaving_for_a_new_login().await;
        if closing {
            workbench.queue_hold("t", later, true).expect("rewrite it");
        }
        ended(&workbench, &live);
        workbench.inner.live.lock().expect("the runs").clear();
        let on_its_way = next_login_line::waits(&workbench, "t");
        assert_eq!(on_its_way.is_none(), closing);
        workbench.queue_hold("t", later, true).expect("rewrite it");
        assert_eq!(next(&workbench), None, "closing: {closing}");
        workbench.queue_edit("t", later, "new words").expect("save it");
        assert_eq!(next(&workbench), Some(later), "closing: {closing}");
        if let Some(old) = on_its_way {
            assert!(
                !next_login_line::goes(&workbench, "t", old),
                "a send with the old words stops"
            );
        }
    }
}
