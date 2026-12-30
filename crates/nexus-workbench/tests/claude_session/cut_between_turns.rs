//! Nexus stops between two turns: the first has ended, the person's next message has its turn, and the agent does not
//! have the message yet. The checkpoint of the first turn holds it there. The next start gives it, once.

use super::waiting::{assert_waits, end};
use super::*;
use nexus_workbench::CONTINUE;
use nexus_workbench::event::NoticeKind;
use nexus_workbench::gateway_owned::{Origin, scoped};

/// How Nexus stops.
#[derive(Debug, Clone, Copy, PartialEq)]
enum By {
    Quit,
    Update,
    MachineStop,
    /// It is killed: the store stays as it is at that moment.
    Death,
}

struct Between {
    s: Setup,
    id: String,
    seqs: Vec<i64>,
    /// While this file is there, no checkpoint is written.
    hold: PathBuf,
}

impl Between {
    /// The turn of `relay` ended, and the first of `queued` waits for its checkpoint.
    async fn new(name: &str, queued: &[&str]) -> Between {
        let s = setup(name);
        let (hold, holding) = hold_checkpoints(&s);
        let log = s.root.join("read").to_string_lossy().into_owned();
        s.host.extra.lock().expect("extra").insert("FAKE_READ_LOG".into(), log);
        let (id, seqs) = start_with_queue(&s, "relay", queued).await;
        std::fs::write(&hold, "").expect("hold the checkpoint");
        finish_relay_turn(&s);
        wait_for(&s.workbench, &id, |events| {
            holding.exists() && waiting::turn_starts(events) == 2
        })
        .await;
        Between { s, id, seqs, hold }
    }

    /// Nexus stops, and starts again on what the stop left.
    async fn restart(&self, by: By) -> Workbench {
        let mut db = self.s.db.clone();
        match by {
            By::Quit => self.s.workbench.shutdown().await,
            By::Update => self.s.workbench.shutdown_for_update().await,
            By::MachineStop => self.s.workbench.shutdown_machine().await,
            By::Death => {
                db = self.s.root.join("after.sqlite3");
                for part in ["", "-wal"] {
                    let file = |db: &PathBuf| PathBuf::from(format!("{}{part}", db.display()));
                    std::fs::copy(file(&self.s.db), file(&db)).expect("the store at that moment");
                }
                self.s.workbench.shutdown().await;
            }
        }
        std::fs::remove_file(&self.hold).expect("release the checkpoint");
        assert_eq!(
            self.given("recall"),
            0,
            "{by:?}: the agent had a message before the stop"
        );
        start(&self.s.host, &db)
    }

    /// How many messages with `words` any agent of the session got.
    fn given(&self, words: &str) -> usize {
        let read = std::fs::read_to_string(self.s.root.join("read")).unwrap_or_default();
        read.lines().filter(|line| line.contains(words)).count()
    }
}

/// Nexus on the store, as an app that goes on with cut turns opens it.
fn start(host: &Arc<TestHost>, db: &std::path::Path) -> Workbench {
    let config = Config {
        scope: "gw|org".into(),
        resume_cut_turns: true,
        shell: nexus_workbench::process::Shell::sh(),
        transcripts: db.parent().map(|dir| dir.join("transcripts")),
        ..Config::default()
    };
    Workbench::new(Store::open(db).expect("store"), host.clone(), config).expect("start again")
}

fn resumed(events: &[StoredEvent]) -> usize {
    let kinds = events.iter().filter_map(|e| e.event.notice_kind());
    kinds.filter(|kind| matches!(kind, NoticeKind::Resumed { .. })).count()
}

const CUT: [TurnStatus; 2] = [TurnStatus::Completed, TurnStatus::Interrupted];

#[tokio::test]
async fn a_message_whose_turn_a_stop_of_nexus_cut_goes_by_itself_once() {
    for by in [By::Quit, By::Update, By::MachineStop, By::Death] {
        let cut = Between::new(&format!("cut-between-{by:?}"), &["first recall", "second recall"]).await;
        let again = cut.restart(by).await;
        let events = wait_for(&again, &cut.id, |events| turn_ends(events).len() == 4).await;
        until_idle(&again, &cut.id).await;
        let done = TurnStatus::Completed;
        assert_eq!(
            turn_ends(&events),
            [done, TurnStatus::Interrupted, done, done],
            "{by:?}"
        );
        assert_eq!(
            (
                cut.given("first recall"),
                cut.given("second recall"),
                cut.given(CONTINUE)
            ),
            (1, 1, 0),
            "{by:?}"
        );
        let heard: Vec<_> = texts(&events)
            .into_iter()
            .filter(|text| text.contains("Heard"))
            .collect();
        assert!(
            heard[0].ends_with("first recall") && heard[1].ends_with("second recall"),
            "{by:?}: {heard:?}"
        );
        assert_eq!(resumed(&events), 1, "{by:?}");
        assert_waits(&events, &[]);
        assert_turns_nest(&events);
        again.shutdown().await;
        end(cut.s).await;
    }
}

#[tokio::test]
async fn after_the_persons_stop_nothing_goes_by_itself() {
    let cut = Between::new("cut-between-stopped", &["first recall", "second recall"]).await;
    cut.s.workbench.interrupt(&cut.id).expect("stop");
    let again = cut.restart(By::Quit).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let events = again.events(&cut.id, 0).expect("events");
    assert_eq!(turn_ends(&events), CUT);
    assert_eq!((cut.given("recall"), cut.given(CONTINUE), resumed(&events)), (0, 0, 0));
    assert_waits(&events, &["first recall", "second recall"]);
    again.shutdown().await;
    end(cut.s).await;
}

#[tokio::test]
async fn a_message_the_person_holds_stays_when_the_cut_turn_goes_on() {
    let cut = Between::new("cut-between-held", &["first recall", "second recall"]).await;
    cut.s.workbench.queue_hold(&cut.id, cut.seqs[1], true).expect("hold");
    let again = cut.restart(By::Quit).await;
    wait_for(&again, &cut.id, |events| turn_ends(events).len() == 3).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let events = again.events(&cut.id, 0).expect("events");
    assert_eq!((cut.given("first recall"), cut.given("second recall")), (1, 0));
    assert_waits(&events, &["second recall"]);
    again.shutdown().await;
    end(cut.s).await;
}

/// The message goes by itself once. A second stop, before the agent has it again, leaves it for the person.
#[tokio::test]
async fn a_second_stop_soon_after_leaves_the_message_waiting() {
    let cut = Between::new("cut-between-twice", &["first recall"]).await;
    *cut.s.host.launch_delay.lock().expect("delay") = Some(Duration::from_secs(20));
    let again = cut.restart(By::Quit).await;
    wait_for(&again, &cut.id, |events| waiting::turn_starts(events) == 3).await;
    again.shutdown().await;
    drop(again);
    *cut.s.host.launch_delay.lock().expect("delay") = None;
    let last = start(&cut.s.host, &cut.s.db);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let events = last.events(&cut.id, 0).expect("events");
    assert_eq!((cut.given("recall"), cut.given(CONTINUE), resumed(&events)), (0, 0, 1));
    assert_waits(&events, &["first recall"]);
    last.queue_steer(&cut.id, cut.seqs[0]).expect("resume");
    wait_for(&last, &cut.id, |events| {
        turn_ends(events).last() == Some(&TurnStatus::Completed)
    })
    .await;
    assert_eq!(cut.given("first recall"), 1);
    last.shutdown().await;
    end(cut.s).await;
}

/// An input of Gateway goes on too: it keeps its id, and has one last end.
#[tokio::test]
async fn an_input_of_gateway_whose_turn_was_cut_goes_by_itself_once() {
    let s = setup("cut-between-gateway");
    let (hold, holding) = hold_checkpoints(&s);
    let log = s.root.join("read").to_string_lossy().into_owned();
    s.host.extra.lock().expect("extra").insert("FAKE_READ_LOG".into(), log);
    let (id, _) = start_with_queue(&s, "relay", &[]).await;
    s.workbench.set_gateway_owner(&id).expect("owner");
    let sent = s
        .workbench
        .send_message_once(&id, "first recall", vec![], "", true, Some("m_1"));
    scoped(Origin::Gateway, sent).await.expect("send");
    std::fs::write(&hold, "").expect("hold the checkpoint");
    finish_relay_turn(&s);
    wait_for(&s.workbench, &id, |events| {
        holding.exists() && waiting::turn_starts(events) == 2
    })
    .await;
    let cut = Between {
        s,
        id,
        seqs: vec![],
        hold,
    };
    let again = cut.restart(By::MachineStop).await;
    let events = wait_for(&again, &cut.id, |events| turn_ends(events).len() == 3).await;
    until_idle(&again, &cut.id).await;
    assert_eq!(turn_ends(&events), [CUT[0], CUT[1], TurnStatus::Completed]);
    assert_eq!((cut.given("first recall"), cut.given(CONTINUE)), (1, 0));
    let input = again.input_status(&cut.id, "m_1", false).expect("status");
    assert_eq!(
        (input["state"].as_str(), input["status"].as_str()),
        (Some("ended"), Some("completed")),
        "{input}"
    );
    again.shutdown().await;
    end(cut.s).await;
}

/// The turn ended, and a sub-agent it left in the background still runs when Nexus is killed. No run's end says that
/// it stopped, so the next start does, once, and starts nothing.
#[tokio::test]
async fn background_work_lost_in_a_crash_is_said_to_have_stopped_once() {
    let s = setup("cut-between-background");
    let (id, _) = start_with_queue(&s, "bgagent Survey it", &[]).await;
    wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 1).await;
    until_idle(&s.workbench, &id).await;
    let after = s.root.join("after.sqlite3");
    for part in ["", "-wal"] {
        let file = |db: &std::path::Path| PathBuf::from(format!("{}{part}", db.display()));
        std::fs::copy(file(&s.db), file(&after)).expect("the store at that moment");
    }
    let stopped = |events: &[StoredEvent]| {
        let kinds = events.iter().filter_map(|e| e.event.notice_kind());
        kinds.filter(|kind| *kind == NoticeKind::BackgroundEnded).count()
    };
    assert_eq!(
        stopped(&s.workbench.events(&id, 0).expect("events")),
        0,
        "it still runs"
    );
    for run in ["the next start", "the start after it"] {
        let again = start(&s.host, &after);
        let events = again.events(&id, 0).expect("events");
        assert_eq!(stopped(&events), 1, "{run}");
        assert_eq!(waiting::turn_starts(&events), 1, "{run}: it starts nothing");
        again.shutdown().await;
    }
    end(s).await;
}
