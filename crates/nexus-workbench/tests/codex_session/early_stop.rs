//! A stop while Codex still opens the session's thread. Codex has no turn to stop then, and its driver still has the
//! message. The stand-in opens the thread only when a test says so, so the test decides the order, not a clock.

use super::*;

/// Longer than a test runs: a turn that ends is one that the stop ended, not one whose agent Nexus had to end.
const GRACE: Duration = Duration::from_secs(600);

struct Gated {
    s: Setup,
    gate: PathBuf,
}

impl Gated {
    fn new(name: &str) -> Gated {
        let gate = std::env::temp_dir().join(format!("nexus-codex-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&gate);
        let extra = [("FAKE_CODEX_THREAD_GATE", gate.to_str().expect("a UTF-8 path"))];
        let s = setup_with_interrupt_grace(name, &extra, GRACE);
        Gated { s, gate }
    }

    /// The agent's process runs, and Codex has yet to open the thread.
    async fn starting(&self, text: &str) -> String {
        let id = create(&self.s, text, None).await;
        wait_for(&self.s.workbench, &id, |events| {
            events.iter().any(|e| matches!(e.event, WbEvent::Session { .. }))
        })
        .await;
        id
    }

    fn open(&self) {
        std::fs::write(&self.gate, "").expect("open the gate");
    }

    fn events(&self, id: &str) -> Vec<StoredEvent> {
        self.s.workbench.events(id, 0).expect("events")
    }

    async fn end(self) {
        self.s.workbench.shutdown().await;
        let _ = std::fs::remove_file(&self.gate);
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

#[tokio::test]
async fn a_stop_before_codex_opens_the_thread_ends_the_turn_at_once() {
    let gated = Gated::new("early-stop");
    let workbench = &gated.s.workbench;
    let id = gated.starting("slow never read").await;
    workbench.interrupt(&id).expect("stop");
    assert_eq!(turn_ends(&gated.events(&id)), [TurnStatus::Interrupted]);

    // The same agent takes the next message, and that one only.
    workbench.send(&id, "the next one").await.expect("send");
    gated.open();
    let events = wait_for(workbench, &id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted, TurnStatus::Completed]);
    assert_eq!(texts(&events), ["Message 1 of this thread."]);
    assert_eq!(thread(workbench, &id).status, ThreadStatus::Idle);
    assert_eq!(gated.s.host.launches.lock().expect("launches").len(), 1);
    gated.end().await;
}

/// What waits behind the stopped turn follows the rule of every stop: it stays until the person goes on.
#[tokio::test]
async fn a_message_behind_an_early_stop_waits_for_the_person() {
    let gated = Gated::new("early-stop-queue");
    let workbench = &gated.s.workbench;
    let id = gated.starting("slow never read").await;
    workbench.queue(&id, "the one behind").await.expect("queue");
    workbench.interrupt(&id).expect("stop");
    gated.open();
    let events = gated.events(&id);
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted]);
    let starts = events.iter().filter(|e| matches!(e.event, WbEvent::TurnStart { .. }));
    assert_eq!(starts.count(), 1, "nothing starts by itself");

    workbench.send(&id, "go on").await.expect("send");
    let events = wait_for(workbench, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(turn_ends(&events)[1..], [TurnStatus::Completed; 2]);
    gated.end().await;
}
