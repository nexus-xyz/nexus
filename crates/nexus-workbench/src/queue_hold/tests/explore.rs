//! Every short sequence of queue actions, checked after each step against `turn_state`'s rules.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::event::WbEvent;
use crate::steered_notices::{NoticeKind, TurnCause};
use crate::turn_state::{Facts, broken_rules};

/// Messages seen to settle, so the once-only check cannot pass by seeing none.
static SETTLED: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy)]
enum Action {
    Send,
    Hold,
    Release,
    Edit,
    CancelFirst,
    CancelLast,
    SendNow,
    Interrupt,
    Result,
    Notice,
    NoticeEnds,
    Stop,
}

const ACTIONS: [Action; 12] = [
    Action::Send,
    Action::Hold,
    Action::Release,
    Action::Edit,
    Action::CancelFirst,
    Action::CancelLast,
    Action::SendNow,
    Action::Interrupt,
    Action::Result,
    Action::Notice,
    Action::NoticeEnds,
    Action::Stop,
];

fn waiting(live: &Live) -> Vec<i64> {
    let state = live.state();
    state
        .turns
        .iter()
        .filter(|turn| turn.held.is_some())
        .filter_map(|turn| turn.seq)
        .collect()
}

/// An agent that takes anything said to it. `Quiet` refuses all but the person's messages.
struct Takes;

impl Protocol for Takes {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }

    fn say_with_seq(&mut self, _: Say, _: Option<i64>) -> Vec<Out> {
        vec![]
    }

    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

/// Applies one action. False: the action means nothing here, so this branch is not a new sequence.
async fn apply(workbench: &Workbench, live: &Arc<Live>, action: Action) -> bool {
    let queue = waiting(live);
    let (first, last) = (queue.first().copied(), queue.last().copied());
    // What the engine refuses is a fine answer. Only the state it leaves behind is checked.
    let _ = match action {
        Action::Send => workbench.queue("t", "m").await,
        Action::Hold | Action::Release => match first {
            Some(seq) => workbench.queue_hold("t", seq, matches!(action, Action::Hold)),
            None => return false,
        },
        Action::Edit => match first {
            Some(seq) => workbench.queue_edit("t", seq, "again"),
            None => return false,
        },
        Action::CancelFirst | Action::CancelLast => {
            match if matches!(action, Action::CancelFirst) {
                first
            } else {
                last
            } {
                Some(seq) => workbench.queue_cancel("t", seq),
                None => return false,
            }
        }
        Action::SendNow => match first {
            Some(seq) => workbench.queue_steer("t", seq),
            None => return false,
        },
        Action::Interrupt => workbench.interrupt("t"),
        Action::Result => {
            if !live.state().has_open_turn() {
                return false;
            }
            workbench.handle("t", live, result())
        }
        Action::Notice => {
            let mut state = live.state();
            let Some(turn) = state.turns.front().map(|turn| turn.id.clone()) else {
                return false;
            };
            state
                .steered_notices
                .push("notice".into(), NoticeKind::Other, None, Some(turn), Instant::now());
            Ok(())
        }
        Action::NoticeEnds => {
            if !live.state().steered_notices.holds() {
                return false;
            }
            live.state().steered_notices = Default::default();
            workbench.resume_queue("t", live, false)
        }
        Action::Stop => {
            live.state().stop = Some(StopReason::Stop);
            workbench.finish("t", live, (0, None), Instant::now()).await;
            Ok(())
        }
    };
    true
}

/// Runs `path` on a new session with one turn under way. What it breaks after its last step.
async fn run(path: &[Action]) -> Option<Vec<String>> {
    let (workbench, _) = fixture();
    let (live, _input) = test_live(Takes);
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    workbench
        .begin_turn("t", &live, false, None, true, TurnCause::Ordinary)
        .expect("start a turn");
    for &action in path {
        if !apply(&workbench, &live, action).await {
            return None;
        }
    }
    let mut broken: Vec<String> = broken_rules(&Facts::of(&live.state()))
        .into_iter()
        .map(|rule| format!("{rule:?}"))
        .collect();
    // A message settles at most once: delivered, dropped or taken back.
    let mut settled = HashMap::<i64, usize>::new();
    for row in workbench.events("t", 0).expect("the log") {
        match row.event {
            WbEvent::QueueDelivered { seq } | WbEvent::QueueDropped { seq } | WbEvent::QueueCancel { seq } => {
                *settled.entry(seq).or_default() += 1;
            }
            _ => {}
        }
    }
    SETTLED.fetch_add(settled.len(), Ordering::Relaxed);
    if settled.values().any(|&times| times > 1) {
        broken.push("SettledTwice".into());
    }
    Some(broken)
}

#[tokio::test]
async fn short_queue_sequences_break_only_the_known_rule() {
    let depth: usize = std::env::var("QUEUE_DEPTH")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(4);
    let mut frontier: Vec<Vec<Action>> = vec![vec![]];
    let mut shortest = BTreeMap::<String, Vec<Action>>::new();
    let mut count = 0usize;
    for _ in 0..depth {
        let mut next = Vec::new();
        for path in &frontier {
            for action in ACTIONS {
                let mut longer = path.clone();
                longer.push(action);
                let Some(broken) = run(&longer).await else { continue };
                count += 1;
                for rule in broken {
                    shortest.entry(rule).or_insert_with(|| longer.clone());
                }
                if !matches!(action, Action::Stop) {
                    next.push(longer);
                }
            }
        }
        frontier = next;
    }
    println!("sequences: {count}");
    for (rule, path) in &shortest {
        println!("BROKEN {rule}: {path:?}");
    }
    assert!(SETTLED.load(Ordering::Relaxed) > 0, "no message settled");
    // Known: `taking_back_the_last_message_a_notice_holds_leaves_an_empty_pause`.
    let known = ["PausedWithNothing"];
    let new: Vec<_> = shortest.keys().filter(|rule| !known.contains(&rule.as_str())).collect();
    assert!(new.is_empty(), "newly broken: {new:?}");
}
