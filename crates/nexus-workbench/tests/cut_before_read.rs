//! Nexus stops while a message is on its way to the agent. The message is in the agent's input, and the agent has not
//! read it. It must reach the agent after the restart, once, whatever stopped Nexus.
//!
//! The stand-ins read a `gated` line only when a file is there, so a test decides what the agent has, not a clock.

use crate::support;

use std::path::PathBuf;
use std::time::Duration;

use nexus_workbench::event::{NoticeKind, SessionAgent, StoredEvent, ThreadStatus, TurnStatus, WbEvent};
use nexus_workbench::gateway_owned::{Origin, scoped};
use nexus_workbench::store::Store;
use nexus_workbench::{CONTINUE, Config, NewThread, Workbench};
use support::*;

/// How Nexus stops.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    /// It is killed, or the computer loses power: the store stays as it is at that moment.
    Death,
    /// An ordinary stop: a quit, an update, a restart of the computer.
    Stop,
}

/// Where the message is when Nexus stops.
#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    /// In the agent's input.
    Input,
    /// With Codex, whose conversation is not open yet.
    Opening,
}

struct Cut {
    s: Setup,
    id: String,
    /// The workbench that was killed. Its agent still waits at the gate, and gets nothing more.
    dead: Option<Workbench>,
    /// Where the store is since the last start.
    place: PathBuf,
}

fn resumes(config: Config) -> Config {
    Config {
        resume_cut_turns: true,
        ..config
    }
}

impl Cut {
    async fn new(agent: SessionAgent, at: At, first: &str) -> Cut {
        let s = setup_with("cut-before-read", bounded(), false, resumes);
        let gate = match at {
            At::Input => "FAKE_READ_GATE",
            At::Opening => "FAKE_CODEX_THREAD_GATE",
        };
        let path = |name: &str| s.root.join(name).to_string_lossy().into_owned();
        s.host.extra.lock().expect("extra").extend([
            (gate.to_owned(), path("never")),
            ("FAKE_READ_LOG".to_owned(), path("read-before")),
        ]);
        let new = NewThread {
            agent,
            ..new_root(&s.project, first)
        };
        let id = s.workbench.create_thread(new).await.expect("start").id;
        let place = s.root.clone();
        Cut {
            s,
            id,
            dead: None,
            place,
        }
    }

    /// Nexus stops by `end`, and starts again with agents that read at once.
    async fn restart(&mut self, end: End) -> Workbench {
        self.stop(end).await;
        self.open("gw|org")
    }

    async fn stop(&mut self, end: End) {
        let root = &self.s.root;
        let file = |dir: &PathBuf, end: &str| dir.join(format!("workbench.sqlite3{end}"));
        let place = match end {
            End::Stop => {
                self.s.workbench.shutdown().await;
                // On a busy computer the agent can outlast the stop. A real Nexus is gone by the next start, and writes
                // nothing more.
                until_stopped(&self.s.workbench, &self.id).await;
                root.clone()
            }
            End::Death => {
                let copy = root.join("after");
                std::fs::create_dir_all(&copy).expect("folder");
                for part in ["", "-wal"] {
                    std::fs::copy(file(root, part), file(&copy, part)).expect("the store at that moment");
                }
                self.dead = Some(self.s.workbench.clone());
                copy
            }
        };
        let mut extra = self.s.host.extra.lock().expect("extra").clone();
        extra.remove("FAKE_READ_GATE");
        extra.remove("FAKE_CODEX_THREAD_GATE");
        let log = root.join("read-after").to_string_lossy().into_owned();
        extra.insert("FAKE_READ_LOG".into(), log);
        *self.s.host.extra.lock().expect("extra") = extra;
        self.place = place;
    }

    /// Nexus on the store, as it starts in `scope`.
    fn open(&self, scope: &str) -> Workbench {
        let store = Store::open(&self.place.join("workbench.sqlite3")).expect("store");
        let config = resumes(Config {
            scope: scope.into(),
            worktrees: Some(self.s.root.join("worktrees")),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        });
        Workbench::new(store, self.s.host.clone(), config).expect("start again")
    }

    /// How many messages with `words` the agents read, before the stop and after it.
    fn read(&self, words: &str) -> [usize; 2] {
        ["read-before", "read-after"].map(|name| {
            let text = std::fs::read_to_string(self.s.root.join(name)).unwrap_or_default();
            let given = |line: &&str| !line.contains("\"method\"") || line.contains("\"turn/start\"");
            text.lines().filter(given).filter(|line| line.contains(words)).count()
        })
    }

    async fn end(self, again: Workbench) {
        again.shutdown().await;
        if let Some(dead) = self.dead {
            dead.shutdown().await;
        }
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

fn resumed(events: &[StoredEvent]) -> usize {
    let kinds = events.iter().filter_map(|e| e.event.notice_kind());
    kinds.filter(|kind| matches!(kind, NoticeKind::Resumed { .. })).count()
}

/// The log once `turns` turns ended and the session rests, or as it is after a while.
async fn rests(workbench: &Workbench, id: &str, turns: usize) -> Vec<StoredEvent> {
    for _ in 0..300 {
        let events = workbench.events(id, 0).expect("events");
        if turn_ends(&events).len() >= turns && thread(workbench, id).status == ThreadStatus::Idle {
            return events;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    workbench.events(id, 0).expect("events")
}

/// The message that starts a turn. The agent has nothing to continue, so it gets the message, and no Continue.
#[tokio::test]
async fn a_message_the_agent_never_read_starts_its_turn_again() {
    let cases = [
        (SessionAgent::Claude, At::Input, End::Death),
        (SessionAgent::Claude, At::Input, End::Stop),
        (SessionAgent::Codex, At::Input, End::Death),
        (SessionAgent::Codex, At::Input, End::Stop),
        (SessionAgent::Codex, At::Opening, End::Death),
        (SessionAgent::Codex, At::Opening, End::Stop),
    ];
    let runs = cases.map(|(agent, at, end)| async move {
        let mut cut = Cut::new(agent, at, "gated hello").await;
        let id = cut.id.clone();
        cut.s
            .wait_for_event(&id, |events| {
                events.iter().any(|e| matches!(e.event, WbEvent::Session { .. }))
            })
            .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let again = cut.restart(end).await;
        let events = rests(&again, &id, 2).await;
        let found = (
            turn_ends(&events),
            resumed(&events),
            cut.read("gated hello"),
            cut.read(CONTINUE),
        );
        cut.end(again).await;
        ((agent, at, end), found)
    });
    let whole = (vec![TurnStatus::Interrupted, TurnStatus::Completed], 1, [0, 1], [0, 0]);
    let wrong: Vec<_> = futures::future::join_all(runs)
        .await
        .into_iter()
        .filter(|(_, found)| *found != whole)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A message for the turn that runs. The agent goes on with the turn, and then gets the message.
#[tokio::test]
async fn a_message_the_agent_never_read_in_its_turn_follows_the_turn() {
    // Each is at work when Nexus stops.
    let agents = [
        (SessionAgent::Claude, "slow ticking"),
        (SessionAgent::Codex, "slow subagent"),
    ];
    let cases = agents.map(|agent| [(agent, End::Death), (agent, End::Stop)]);
    let runs = cases.into_iter().flatten().map(|((agent, first), end)| async move {
        let mut cut = Cut::new(agent, At::Input, first).await;
        let id = cut.id.clone();
        let read = |events: &[StoredEvent]| events.iter().any(|e| matches!(e.event, WbEvent::Read { .. }));
        cut.s.wait_for_event(&id, read).await;
        cut.s.workbench.send(&id, "gated extra").await.expect("send");
        tokio::time::sleep(Duration::from_millis(200)).await;
        let again = cut.restart(end).await;
        let events = rests(&again, &id, 3).await;
        let found = (
            turn_ends(&events),
            cut.read("slow"),
            cut.read(CONTINUE),
            cut.read("gated extra"),
        );
        cut.end(again).await;
        ((agent, end), found, events)
    });
    let done = TurnStatus::Completed;
    let whole = (vec![TurnStatus::Interrupted, done, done], [1, 0], [0, 1], [0, 1]);
    let wrong: Vec<_> = futures::future::join_all(runs)
        .await
        .into_iter()
        .filter(|(_, found, _)| *found != whole)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The agent said that it read the message, and wrote nothing of it before it ended. Nobody can tell whether it has it,
/// so the message waits for the person, and nothing runs by itself.
#[tokio::test]
async fn a_message_nobody_can_tell_about_waits_for_the_person() {
    for end in [End::Death, End::Stop] {
        let mut cut = Cut::new(SessionAgent::Codex, At::Input, "slow").await;
        let id = cut.id.clone();
        let read = |events: &[StoredEvent]| events.iter().any(|e| matches!(e.event, WbEvent::Read { .. }));
        cut.s.wait_for_event(&id, read).await;
        let again = cut.restart(end).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let events = again.events(&id, 0).expect("events");
        assert_eq!(turn_ends(&events), [TurnStatus::Interrupted], "{end:?}");
        assert_eq!((resumed(&events), cut.read("slow")), (0, [1, 0]), "{end:?}");
        let waits = |e: &StoredEvent| matches!(e.event, WbEvent::QueueNoticeHold { held: true, .. });
        assert!(events.iter().any(waits), "{end:?}: {events:#?}");

        // Another start changes nothing.
        again.shutdown().await;
        drop(again);
        let again = cut.open("gw|org");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(cut.read("slow"), [1, 0], "{end:?}: the second start");

        // The person goes on, and it follows, as every message that waits.
        again.send(&id, "hello").await.expect("send");
        for _ in 0..200 {
            if cut.read("slow") == [1, 1] {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!((cut.read("hello"), cut.read("slow")), ([0, 1], [1, 1]), "{end:?}");
        cut.end(again).await;
    }
}

/// A session that Gateway owns, with input `m_1` in the agent's input and not read.
async fn gateway_input() -> Cut {
    let cut = Cut::new(SessionAgent::Codex, At::Input, "hello").await;
    cut.s
        .wait_for_event(&cut.id, |events| turn_ends(events) == [TurnStatus::Completed])
        .await;
    cut.s.workbench.set_gateway_owner(&cut.id).expect("owner");
    from_gateway(&cut.s.workbench, &cut.id, "gated input", "m_1").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    cut
}

async fn from_gateway(workbench: &Workbench, id: &str, text: &str, input: &str) {
    let sent = workbench.send_message_once(id, text, vec![], "", false, Some(input));
    scoped(Origin::Gateway, sent).await.expect("send");
}

/// An input that Gateway sent is one turn for Gateway, also when the agent never read it before the stop.
#[tokio::test]
async fn an_input_of_gateway_the_agent_never_read_keeps_its_id() {
    for end in [End::Death, End::Stop] {
        let mut cut = gateway_input().await;
        let id = cut.id.clone();
        let again = cut.restart(end).await;
        rests(&again, &id, 3).await;
        let input = again.input_status(&id, "m_1", false).expect("status");
        assert_eq!(
            (
                input["state"].as_str(),
                input["status"].as_str(),
                cut.read("gated input")
            ),
            (Some("ended"), Some("completed"), [0, 1]),
            "{end:?}: {input}"
        );
        cut.end(again).await;
    }
}

/// What Gateway does before the input goes to the agent again.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Meanwhile {
    Interrupts,
    SendsAnother,
    Fences,
}

/// An input that waits to go again and gets its last end from Gateway never runs: not in the resume, and not behind
/// the next input.
#[tokio::test]
async fn an_input_of_gateway_that_ended_before_it_went_again_never_runs() {
    for (meanwhile, reason) in [
        (Meanwhile::Interrupts, "interrupted"),
        (Meanwhile::SendsAnother, "not_resumed"),
        (Meanwhile::Fences, "fenced"),
    ] {
        let mut cut = gateway_input().await;
        let id = cut.id.clone();
        cut.stop(End::Death).await;
        // The host knows whose session this is, and its sign-in is not checked yet: the input waits.
        let again = cut.open("local");
        again.set_scope("gw|org");
        again.hold_cut_turns();
        let events = again.events(&id, 0).expect("events");
        let waits = |e: &StoredEvent| matches!(e.event, WbEvent::QueueNoticeHold { held: true, .. });
        assert!(events.iter().any(waits), "{meanwhile:?}: {events:#?}");
        match meanwhile {
            Meanwhile::Interrupts => assert_eq!(again.interrupt_input(&id, "m_1").expect("stop"), "interrupted"),
            Meanwhile::SendsAnother => {}
            Meanwhile::Fences => again.fence_thread(&id).expect("fence"),
        }
        if meanwhile != Meanwhile::Fences {
            from_gateway(&again, &id, "next input", "m_2").await;
        }
        again.resume_cut_turns();
        let events = rests(&again, &id, 4).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let input = again.input_status(&id, "m_1", false).expect("status");
        assert_eq!(
            (input["state"].as_str(), input["reason"].as_str()),
            (Some("ended"), Some(reason)),
            "{input}"
        );
        let next = usize::from(meanwhile != Meanwhile::Fences);
        assert_eq!(
            (cut.read("gated input"), cut.read("next input")),
            ([0, 0], [0, next]),
            "{meanwhile:?}: {events:#?}"
        );
        cut.end(again).await;
    }
}
