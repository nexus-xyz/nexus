//! Every short sequence of queue actions followed by a host restart. `kept_line` promises that a waiting message is
//! kept, in order, when Nexus or the computer stops.

use super::*;
use crate::steered_notices::TurnCause;

#[derive(Debug, Clone, Copy)]
enum Step {
    Send,
    Edit,
    CancelFirst,
    MoveLast,
    SendNow,
    Interrupt,
    Done,
    Failed,
    Stop,
}

const STEPS: [Step; 9] = [
    Step::Send,
    Step::Edit,
    Step::CancelFirst,
    Step::MoveLast,
    Step::SendNow,
    Step::Interrupt,
    Step::Done,
    Step::Failed,
    Step::Stop,
];

/// How the host went away.
#[derive(Debug, Clone, Copy)]
enum End {
    Crash,
    Quit,
}

/// An agent that takes anything said to it.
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

/// The waiting messages in `live`'s line, the next one first.
fn waiting(live: &Live) -> Vec<i64> {
    let state = live.state();
    state
        .turns
        .iter()
        .filter(|turn| turn.held.is_some())
        .filter_map(|turn| turn.seq)
        .collect()
}

async fn apply(workbench: &Workbench, live: &Arc<Live>, step: Step) -> bool {
    let queue = waiting(live);
    let (first, last) = (queue.first().copied(), queue.last().copied());
    let open = live.state().has_open_turn();
    // A refusal is a fine answer. Only what is left behind is checked.
    let _ = match step {
        Step::Send => workbench.queue("t", "m").await,
        Step::Edit => match first {
            Some(seq) => workbench.queue_edit("t", seq, "again"),
            None => return false,
        },
        Step::CancelFirst => match first {
            Some(seq) => workbench.queue_cancel("t", seq),
            None => return false,
        },
        Step::MoveLast => match (first, last) {
            (Some(first), Some(last)) if first != last => workbench.queue_move("t", last, Some(first)),
            _ => return false,
        },
        Step::SendNow => match last {
            Some(seq) => workbench.queue_steer("t", seq),
            None => return false,
        },
        Step::Interrupt => workbench.interrupt("t"),
        Step::Done | Step::Failed => {
            if !open {
                return false;
            }
            let mut out = result();
            if let Out::Result { error, .. } = &mut out
                && matches!(step, Step::Failed)
            {
                *error = Some("failed".into());
            }
            workbench.handle("t", live, out)
        }
        Step::Stop => {
            live.state().stop = Some(StopReason::Stop);
            workbench.finish("t", live, (0, None), Instant::now()).await;
            Ok(())
        }
    };
    true
}

/// Runs `path`, ends the host as `end` says and starts it again. What the restart lost or reordered.
async fn run(path: &[Step], end: End) -> Option<Option<String>> {
    let dir = std::env::temp_dir().join(format!("nexus-restart-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("folder");
    let database = dir.join("workbench.db");
    let (workbench, _) = fixture_with(Store::open(&database).expect("store"), Arc::new(Quiet::default()));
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
    let mut valid = true;
    for &step in path {
        if !apply(&workbench, &live, step).await {
            valid = false;
            break;
        }
    }
    let mut problem = None;
    if valid {
        // What waits now: kept already, then what the run still holds in line.
        let stopped = matches!(path.last(), Some(Step::Stop));
        let state = (!stopped).then(|| live.state());
        let mut before: Vec<i64> = workbench
            .kept("t", state.as_deref())
            .expect("kept")
            .iter()
            .map(|kept| kept.seq)
            .collect();
        drop(state);
        if !stopped {
            before.extend(waiting(&live));
        }
        if matches!(end, End::Quit) && !stopped {
            live.state().stop = Some(StopReason::Quit);
            workbench.finish("t", &live, (0, None), Instant::now()).await;
        }
        drop(workbench);
        let config = Config {
            scope: "scope-a".into(),
            ..Config::default()
        };
        let store = Store::open(&database).expect("store again");
        let again = Workbench::new(store, Arc::new(Quiet::default()), config).expect("restart");
        let after: Vec<i64> = again
            .kept("t", None)
            .expect("kept")
            .iter()
            .map(|kept| kept.seq)
            .collect();
        let owed = again.reader().owed_messages("t").expect("owed");
        // The messages that waited, as they are ordered now.
        let survived: Vec<i64> = after.iter().copied().filter(|seq| before.contains(seq)).collect();
        if let Some(lost) = before.iter().find(|seq| !after.contains(seq)) {
            problem = Some(format!("Lost: message {lost} waited, and is gone after the restart"));
        } else if survived != before {
            problem = Some(format!("Reordered: {before:?} became {survived:?}"));
        } else if owed.iter().any(|seq| !after.contains(seq)) {
            problem = Some(format!("Stranded: owed {owed:?}, shown {after:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    valid.then_some(problem)
}

#[tokio::test]
async fn a_restart_keeps_every_waiting_message_in_order() {
    let depth: usize = std::env::var("QUEUE_DEPTH")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(3);
    let mut frontier: Vec<Vec<Step>> = vec![vec![]];
    let mut problems = std::collections::BTreeMap::<String, String>::new();
    let mut count = 0usize;
    for _ in 0..depth {
        let mut next = Vec::new();
        for path in &frontier {
            for step in STEPS {
                let mut longer = path.clone();
                longer.push(step);
                let mut valid = false;
                for end in [End::Crash, End::Quit] {
                    let Some(problem) = run(&longer, end).await else {
                        continue;
                    };
                    valid = true;
                    count += 1;
                    if let Some(problem) = problem {
                        let kind = problem.split(':').next().unwrap_or_default().to_string();
                        let example = format!("{end:?} after {longer:?}: {problem}");
                        problems.entry(kind).or_insert(example);
                    }
                }
                if valid && !matches!(step, Step::Stop) {
                    next.push(longer);
                }
            }
        }
        frontier = next;
    }
    println!("restarts: {count}");
    assert!(problems.is_empty(), "{problems:#?}");
}
