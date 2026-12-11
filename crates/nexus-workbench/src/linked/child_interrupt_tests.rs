use super::*;
use crate::driver::{Out, Protocol};
use crate::event::Usage;
use crate::store::Store;
use crate::test_live::test_live;
use crate::{Config, Emit, Host, Input, Launch, LaunchRequest, ProcessEnd, Result};
use futures::future::BoxFuture;
use std::time::Instant;
use tokio::sync::{mpsc, watch};

struct NoopHost;

impl Host for NoopHost {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { panic!("interrupt tests never launch") })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

struct RecordingProtocol;

impl Protocol for RecordingProtocol {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }

    fn say(&mut self, say: Say) -> Vec<Out> {
        vec![Out::Reply(match say {
            Say::User { text, .. } => text,
            Say::Interrupt { .. } => "interrupt".into(),
            _ => panic!("unexpected command"),
        })]
    }

    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

fn turn(phase: TurnPhase) -> Turn {
    Turn {
        id: "turn_before".into(),
        phase,
        started: Instant::now(),
        stopping: false,
        held: None,
        editing: false,
        seq: None,
        person: false,
        notice: false,
    }
}

fn fixture(phase: TurnPhase) -> (Workbench, Arc<Live>, mpsc::UnboundedReceiver<Input>) {
    let wb = Workbench::new(
        Store::in_memory().expect("store"),
        Arc::new(NoopHost),
        Config::default(),
    )
    .expect("workbench");
    let (live, input) = test_live(RecordingProtocol);
    {
        let mut state = live.state();
        state.spawned = true;
        state.turns.push_back(turn(phase));
    }
    (wb, live, input)
}

#[test]
fn an_interrupt_can_only_target_the_current_linked_turn() {
    for phase in [TurnPhase::Active, TurnPhase::Waiting] {
        let mut turn = turn(phase);
        assert!(can_interrupt(&turn, None));
        assert!(can_interrupt(&turn, Some("turn_before")));
        assert!(!can_interrupt(&turn, Some("turn_after")));
        turn.person = true;
        assert!(!can_interrupt(&turn, Some("turn_before")));
    }
    for phase in [TurnPhase::InterruptRequested, TurnPhase::ResultReady] {
        assert!(!can_interrupt(&turn(phase), Some("turn_before")));
    }
}

#[test]
fn a_next_turn_reservation_requires_interrupt_timing_and_a_busy_delivery() {
    for delivery in [ChildDelivery::Steer, ChildDelivery::Queue, ChildDelivery::Unavailable] {
        assert!(next_turn(MessageTiming::Interrupt, &delivery));
        assert!(!next_turn(MessageTiming::Normal, &delivery));
    }
    assert!(!next_turn(MessageTiming::Interrupt, &ChildDelivery::Idle));
    assert!(!next_turn(MessageTiming::Normal, &ChildDelivery::Idle));
}

#[test]
fn a_result_after_capture_prevents_the_interrupt() {
    let (wb, live, mut input) = fixture(TurnPhase::Active);
    let target = ChildTurn::capture(live.clone()).expect("capture active turn");
    live.mark_result(&[Out::Result {
        total_cost_usd: None,
        duration_ms: 0,
        error: None,
        interrupted: false,
        context_window: None,
    }]);
    assert!(!target.interrupt(&wb, "child"));
    assert!(matches!(input.try_recv(), Err(mpsc::error::TryRecvError::Empty)));
    assert!(live.state().interrupt_after_release.is_none());
}

#[tokio::test]
async fn a_checkpoint_held_prompt_goes_out_before_its_interrupt() {
    let (wb, live, mut input) = fixture(TurnPhase::Waiting);
    let (written, checkpoint) = watch::channel(false);
    {
        let mut state = live.state();
        state.checkpoint = Some(checkpoint);
        state.releasing = true;
        state.line_up(
            None,
            Say::User {
                text: "prompt".into(),
                images: vec![],
            },
        );
    }
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert("child".into(), live.clone());
    let target = ChildTurn::capture(live.clone()).expect("capture waiting turn");
    assert!(target.interrupt(&wb, "child"));
    assert!(matches!(input.try_recv(), Err(mpsc::error::TryRecvError::Empty)));
    // The prior prompt's sender can reach its release check after this turn takes the front.
    interrupt_released(&wb, "child", &live, "turn_before");
    assert!(matches!(input.try_recv(), Err(mpsc::error::TryRecvError::Empty)));
    {
        let state = live.state();
        let source = state.interrupt_after_release.as_ref().expect("armed interrupt");
        assert!(source.applies_to(state.turns.front()));
        assert!(state.blocks_linked_steer());
    }
    wb.send_lined_up("child", &live).expect("wait for checkpoint");
    assert!(matches!(input.try_recv(), Err(mpsc::error::TryRecvError::Empty)));
    written.send(true).expect("finish checkpoint");
    for expected in ["prompt", "interrupt"] {
        let line = tokio::time::timeout(std::time::Duration::from_secs(1), input.recv())
            .await
            .expect("command sent");
        assert!(matches!(line, Some(Input::Line(line)) if line == expected));
    }
}

#[tokio::test]
async fn a_deferred_halt_replaces_a_child_interrupt_and_blocks_steering() {
    let (wb, live, _) = fixture(TurnPhase::Waiting);
    live.state().releasing = true;
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert("child".into(), live.clone());
    let target = ChildTurn::capture(live.clone()).expect("capture waiting turn");
    assert!(target.interrupt(&wb, "child"));

    wb.stop_turn("child", InterruptSource::Halt).expect("halt turn");
    let state = live.state();
    assert!(matches!(state.interrupt_after_release, Some(InterruptSource::Halt)));
    assert!(state.blocks_linked_steer());
}
