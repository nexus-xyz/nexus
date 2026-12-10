//! One capture, run on the Gateway's runtime: the state machine (`capture.rs`) with its effects carried out.
//!
//! - It creates the meeting, then opens both streams.
//! - Every [`TICK`] it posts the oldest finished turns, one post at a time, and checks the stop limits (`limits.rs`).
//! - Every [`HEARTBEAT_EVERY`] it sends a heartbeat, well inside the Gateway's two-minute timeout.
//! - A 409 `meeting_not_recording` on either stops it at once.
//! - The network may drop: turns wait in memory (`turns.rs`) and go out when it is back, after the end too (a late
//!   flush), for at most [`LATE_FLUSH_FOR`]. Nothing is written to disk.
//! - On quit it tries one end within [`QUIT_DEADLINE`]. Otherwise the Gateway ends the meeting when the heartbeat stops.

use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;
use futures::{FutureExt as _, StreamExt as _};
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, timeout};

use nexus_client::meetings::{
    Channel, CreateMeeting, MeetingCreated, MeetingError, MeetingState, StopReason, TURNS_EVERY_SECONDS, TurnsAppended,
};

use crate::api::{ApiError, MeetingsApi};
use crate::capture::{Effect, Event, Failure, Note, Started, State, step};
use crate::limits::{self, Clock};
use crate::streams::{AudioStreams, StreamEvent};
use crate::transcript::Reader;
use crate::turns::Turns;

/// How often turns go out and the limits are checked.
pub const TICK: Duration = Duration::from_secs(TURNS_EVERY_SECONDS);
/// How often a heartbeat goes out.
pub const HEARTBEAT_EVERY: Duration = Duration::from_secs(30);
/// The longest wait for the end call.
pub const END_DEADLINE: Duration = Duration::from_secs(10);
/// The longest the app waits on quit.
pub const QUIT_DEADLINE: Duration = Duration::from_secs(2);
/// How long turns still try to go out after the capture ended.
pub const LATE_FLUSH_FOR: Duration = Duration::from_secs(10 * 60);

/// What a capture records, and its limits.
#[derive(Clone, Debug)]
pub struct Plan {
    pub create: CreateMeeting,
    /// The longest capture, from the Gateway's status.
    pub max: Duration,
    /// When the calendar event ends, from the capture's start; none without an event.
    pub event_ends_in: Option<Duration>,
}

impl Plan {
    /// A capture of calendar event `event`, or titled `title` without one, at `now`, for at most `max_seconds`.
    pub fn new(
        event: Option<&crate::calendar::Item>,
        title: &str,
        max_seconds: u64,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Plan {
        Plan {
            create: event.map_or_else(
                || crate::calendar::untitled_create(title),
                crate::calendar::Item::create,
            ),
            max: Duration::from_secs(max_seconds),
            event_ends_in: event
                .and_then(crate::calendar::Item::ends)
                .map(|ends| (ends - now).to_std().unwrap_or_default()),
        }
    }

    pub fn title(&self) -> &str {
        &self.create.title
    }
}

/// What the pill and the app read.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub state: State,
    /// When the meeting was created: the pill's clock.
    pub since: Option<std::time::Instant>,
    /// Turns not yet on the Gateway.
    pub unsent: usize,
}

enum Command {
    Stop,
    Quit(oneshot::Sender<()>),
    Dismiss,
}

/// A running capture. Dropping it quits the capture, as the app quitting does.
pub struct Capture {
    commands: UnboundedSender<Command>,
    snapshot: watch::Receiver<Snapshot>,
}

impl Capture {
    /// Start a capture on `runtime`. `notify` shows a system notification.
    pub fn start(
        runtime: &tokio::runtime::Handle,
        api: Arc<dyn MeetingsApi>,
        streams: Arc<dyn AudioStreams>,
        plan: Plan,
        notify: Arc<dyn Fn(Note) + Send + Sync>,
    ) -> Capture {
        let (commands, received) = unbounded();
        let (publish, snapshot) = watch::channel(Snapshot {
            state: State::Idle,
            since: None,
            unsent: 0,
        });
        runtime.spawn(Driver::new(api, streams, plan, notify, publish).run(received));
        Capture { commands, snapshot }
    }

    pub fn stop(&self) {
        self.commands.unbounded_send(Command::Stop).ok();
    }

    /// Close an ended or failed capture.
    pub fn dismiss(&self) {
        self.commands.unbounded_send(Command::Dismiss).ok();
    }

    /// Quit: answers once the capture tried its end, within [`QUIT_DEADLINE`] and a little.
    pub fn quit(&self) -> oneshot::Receiver<()> {
        let (ack, done) = oneshot::channel();
        if let Err(refused) = self.commands.unbounded_send(Command::Quit(ack))
            && let Command::Quit(ack) = refused.into_inner()
        {
            ack.send(()).ok();
        }
        done
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.borrow().clone()
    }

    /// A receiver that wakes on each change.
    pub fn watch(&self) -> watch::Receiver<Snapshot> {
        self.snapshot.clone()
    }
}

/// What a finished call tells the driver.
enum Done {
    Created(Result<MeetingCreated, ApiError>),
    Ended,
    Posted(usize, Result<TurnsAppended, ApiError>),
    Beat(Result<(), ApiError>),
    Unwanted,
}

struct Driver {
    api: Arc<dyn MeetingsApi>,
    streams: Arc<dyn AudioStreams>,
    plan: Plan,
    notify: Arc<dyn Fn(Note) + Send + Sync>,
    publish: watch::Sender<Snapshot>,
    state: State,
    open: Option<Box<dyn Send>>,
    events_tx: UnboundedSender<StreamEvent>,
    events: UnboundedReceiver<StreamEvent>,
    done: FuturesUnordered<BoxFuture<'static, Done>>,
    turns: Turns,
    mic: Reader,
    system: Reader,
    meeting_id: Option<String>,
    since: Option<Instant>,
    last_turn: Option<Instant>,
    finished_at: Option<Instant>,
    posting: bool,
}

/// What a failed create means for the person.
fn create_failure(error: ApiError) -> Failure {
    match error {
        ApiError::Meeting(MeetingError::Disabled) => Failure::Disabled,
        ApiError::Meeting(MeetingError::PolicyOff) => Failure::PolicyOff,
        ApiError::Meeting(MeetingError::CaptureOpen) => Failure::CaptureOpen,
        ApiError::Meeting(_) | ApiError::Status(_) | ApiError::Network => Failure::Unreachable,
    }
}

/// Whether the Gateway will take no more of this meeting: it no longer records, or is gone.
fn gone(error: &ApiError) -> bool {
    error.is(MeetingError::NotRecording) || error.is(MeetingError::NotFound)
}

/// The organization turned meetings off mid-capture: heartbeats and turns are refused, but the end still works.
fn policy_off(error: &ApiError) -> bool {
    error.is(MeetingError::PolicyOff)
}

/// Who another member's capture names; the Gateway may not know their name.
pub const ANOTHER_MEMBER: &str = "Another member";

impl Driver {
    fn new(
        api: Arc<dyn MeetingsApi>,
        streams: Arc<dyn AudioStreams>,
        plan: Plan,
        notify: Arc<dyn Fn(Note) + Send + Sync>,
        publish: watch::Sender<Snapshot>,
    ) -> Driver {
        let (events_tx, events) = unbounded();
        Driver {
            api,
            streams,
            plan,
            notify,
            publish,
            state: State::Idle,
            open: None,
            events_tx,
            events,
            done: FuturesUnordered::new(),
            turns: Turns::default(),
            mic: Reader::new(Channel::Mic),
            system: Reader::new(Channel::System),
            meeting_id: None,
            since: None,
            last_turn: None,
            finished_at: None,
            posting: false,
        }
    }

    async fn run(mut self, mut commands: UnboundedReceiver<Command>) {
        self.apply(Event::Start).await;
        let mut tick = interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut beat = interval(HEARTBEAT_EVERY);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            // In this order: what the streams heard lands before a stop, and a stop before the next tick.
            tokio::select! {
                biased;
                Some(event) = self.events.next() => self.heard(event).await,
                Some(done) = self.done.next(), if !self.done.is_empty() => self.answered(done).await,
                command = commands.next() => match command {
                    Some(Command::Stop) => self.apply(Event::Stop(StopReason::Stopped)).await,
                    Some(Command::Dismiss) => self.apply(Event::Dismiss).await,
                    Some(Command::Quit(ack)) => {
                        self.apply(Event::Quit).await;
                        ack.send(()).ok();
                        self.publish();
                        return;
                    }
                    // The handle was dropped: the app is going away.
                    None => {
                        self.apply(Event::Quit).await;
                        self.publish();
                        return;
                    }
                },
                _ = tick.tick() => self.tick().await,
                _ = beat.tick() => self.beat(),
            }
            self.publish();
            if self.over() {
                break;
            }
        }
        if matches!(self.state, State::Idle) {
            return;
        }
        // Ended or failed, with nothing left to send: no timer runs until the person closes it.
        while let Some(command) = commands.next().await {
            match command {
                Command::Stop => {}
                Command::Dismiss => {
                    self.apply(Event::Dismiss).await;
                    self.publish();
                    return;
                }
                Command::Quit(ack) => {
                    ack.send(()).ok();
                    return;
                }
            }
        }
    }

    /// Nothing left to do: idle again, or ended with every turn sent (or given up on) and no call in flight.
    fn over(&mut self) -> bool {
        if !self.done.is_empty() || self.state.captures() {
            return false;
        }
        if matches!(self.state, State::Idle) {
            return true;
        }
        let late = self.finished_at.is_some_and(|at| at.elapsed() >= LATE_FLUSH_FOR);
        if late && !self.turns.is_empty() {
            log::warn!("meeting capture: {} turns never reached the Gateway", self.turns.len());
            self.turns.forget();
        }
        self.turns.is_empty()
    }

    fn publish(&self) {
        let snapshot = Snapshot {
            state: self.state.clone(),
            since: self.since.map(Instant::into_std),
            unsent: self.turns.len(),
        };
        self.publish.send_if_modified(|shown| {
            let changed = *shown != snapshot;
            *shown = snapshot;
            changed
        });
    }

    async fn apply(&mut self, event: Event) {
        let effects = step(&mut self.state, event);
        if !self.state.captures() && self.finished_at.is_none() && self.meeting_id.is_some() {
            self.finished_at = Some(Instant::now());
        }
        for effect in effects {
            self.run_effect(effect).await;
        }
    }

    async fn run_effect(&mut self, effect: Effect) {
        match effect {
            Effect::Create => {
                let create = self.api.create(self.plan.create.clone());
                self.done.push(create.map(Done::Created).boxed());
            }
            Effect::OpenStreams(id) => self.open = Some(self.streams.open(&id, self.events_tx.clone())),
            Effect::CloseStreams => self.open = None,
            Effect::End(id, reason) => {
                let end = self.api.end(&id, reason);
                self.done.push(
                    async move {
                        // A meeting this call did not reach ends by the Gateway's heartbeat timeout.
                        match timeout(END_DEADLINE, end).await {
                            Ok(Ok(_)) => {}
                            Ok(Err(error)) => log::warn!("meeting capture: the end failed ({error:?})"),
                            Err(_) => log::warn!("meeting capture: the end timed out"),
                        }
                        Done::Ended
                    }
                    .boxed(),
                );
            }
            Effect::EndUnwanted(id) => {
                let end = self.api.end(&id, StopReason::Stopped);
                self.done.push(end.map(|_| Done::Unwanted).boxed());
            }
            Effect::EndBeforeQuit(id) => {
                let batch = self.turns.batch();
                let (api, posted) = (self.api.clone(), batch.len());
                let last = async move {
                    if !batch.is_empty() {
                        api.turns(&id, batch).await.ok();
                    }
                    api.end(&id, StopReason::Stopped).await
                };
                match timeout(QUIT_DEADLINE, last).await {
                    Ok(Ok(_)) => self.turns.sent(posted),
                    Ok(Err(error)) => log::warn!("meeting capture: the end before quitting failed ({error:?})"),
                    Err(_) => log::warn!("meeting capture: the end before quitting timed out"),
                }
            }
            Effect::Notify(note) => (self.notify)(note),
        }
    }

    async fn heard(&mut self, event: StreamEvent) {
        let ms = |since: Option<Instant>| since.map_or(0, |since| since.elapsed().as_millis() as u64);
        match event {
            StreamEvent::MicOpened => self.apply(Event::MicOpened).await,
            StreamEvent::MicFailed(failure) => self.apply(Event::MicFailed(failure)).await,
            StreamEvent::System(system) => self.apply(Event::System(system)).await,
            StreamEvent::Socket(Channel::Mic) => self.mic.opened(ms(self.since)),
            StreamEvent::Socket(Channel::System) => self.system.opened(ms(self.since)),
            StreamEvent::Message(channel, text) => {
                let reader = match channel {
                    Channel::Mic => &mut self.mic,
                    Channel::System => &mut self.system,
                };
                if let Some(heard) = reader.read(&text) {
                    self.turns.push(heard);
                    self.last_turn = Some(Instant::now());
                }
            }
        }
    }

    async fn answered(&mut self, done: Done) {
        match done {
            Done::Created(Ok(created)) if created.created && created.meeting.mine => {
                self.meeting_id = Some(created.meeting.id.clone());
                self.since = Some(Instant::now());
                let started = Started {
                    id: created.meeting.id,
                    title: created.meeting.title,
                };
                self.apply(Event::Created(started)).await;
            }
            Done::Created(Ok(created)) => {
                let name = created.meeting.recorder.name.unwrap_or_else(|| ANOTHER_MEMBER.into());
                let failure = Failure::OtherRecorder(name);
                self.apply(Event::CreateFailed(failure)).await;
            }
            Done::Created(Err(error)) => self.apply(Event::CreateFailed(create_failure(error))).await,
            Done::Ended => self.apply(Event::EndAnswered).await,
            Done::Posted(count, result) => {
                self.posting = false;
                match result {
                    Ok(appended) => {
                        self.turns.sent(count);
                        // The Gateway ended it (its heartbeat timeout) while this app still records.
                        if appended.state != MeetingState::Recording {
                            self.apply(Event::NotRecording).await;
                        }
                    }
                    Err(error) if gone(&error) => {
                        self.turns.forget();
                        self.apply(Event::NotRecording).await;
                    }
                    Err(error) if policy_off(&error) => {
                        self.turns.forget();
                        self.apply(Event::Stop(StopReason::Stopped)).await;
                    }
                    Err(error) => log::info!("meeting capture: turns wait for the network ({error:?})"),
                }
            }
            Done::Beat(Err(error)) if gone(&error) => self.apply(Event::NotRecording).await,
            Done::Beat(Err(error)) if policy_off(&error) => self.apply(Event::Stop(StopReason::Stopped)).await,
            Done::Beat(_) | Done::Unwanted => {}
        }
    }

    async fn tick(&mut self) {
        if let (State::Recording { .. }, Some(since)) = (&self.state, self.since) {
            let now = Instant::now();
            let clock = Clock {
                elapsed: now - since,
                max: self.plan.max,
                after_end: self
                    .plan
                    .event_ends_in
                    .and_then(|ends| now.checked_duration_since(since + ends)),
                quiet: now - self.last_turn.unwrap_or(since),
            };
            if let Some(reason) = limits::due(clock) {
                self.apply(Event::Stop(reason)).await;
            }
        }
        let Some(id) = self.meeting_id.clone() else {
            return;
        };
        if self.posting || self.turns.is_empty() {
            return;
        }
        let batch = self.turns.batch();
        let count = batch.len();
        self.posting = true;
        let post = self.api.turns(&id, batch);
        self.done
            .push(post.map(move |result| Done::Posted(count, result)).boxed());
    }

    fn beat(&mut self) {
        let recording = matches!(
            self.state,
            State::Recording { .. } | State::AskingPermission { meeting: Some(_), .. }
        );
        if let (true, Some(id)) = (recording, &self.meeting_id) {
            let beat = self.api.heartbeat(id);
            self.done.push(beat.map(|result| Done::Beat(result.map(drop))).boxed());
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
