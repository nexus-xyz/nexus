//! One session as an app holds it: its stored events, the text that streams, the open prompts and the turns.
//!
//! [`SessionStore`] takes what a `watchSession` subscription pushes, in order, and applies the rules in
//! `docs/protocol`: skip an event it has, never keep a gap, let a final event replace its streamed text, and drop
//! text it can no longer trust. It does no I/O and knows no UI toolkit. In the desktop app, wrap it in an entity that views
//! observe, and notify when [`SessionStore::apply`] says something changed.
//!
//! [`SessionList`] and [`AccountList`] keep the rows of the list subscriptions in the same way.
//!
//! `fixtures/` holds the session's rules as JSON steps. The TypeScript twin (`packages/kit/src/protocol/session-store.ts`)
//! plays them too, so change both together.

mod lists;
mod partials;
mod turns;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::first_message::FirstMessage;
use nexus_protocol::requests::{SessionAction, SessionRequest};
use nexus_protocol::session::{EventBody, QueuedMessage, SessionLive, SessionPush, StoredEvent};
use nexus_protocol::turn_events;
use nexus_protocol::turns::{OpenPrompt, Turn, TurnState};
use nexus_protocol::wire::Seq;
use nexus_session_types::event::{NoticeKind, WbEvent};
use serde_json::Value;

pub use lists::{AccountList, SessionList};
pub use partials::Partial;
pub use turns::TurnSpan;

use partials::Partials;
use turns::Turns;

/// Where the store stands with its subscription.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Stored events arrive. What the store shows can be old.
    CatchingUp,
    /// Up to date: each new event and delta arrives as the engine makes it.
    Live,
    /// The server ended the subscription. The store is empty. Do not watch again unless the person asks.
    Ended(Box<ErrorObject>),
}

/// What a push did to the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Nothing a view shows changed.
    Unchanged,
    Changed,
    /// The store cannot go on from here: watch the session again from [`SessionStore::after`].
    WatchAgain,
}

/// One session's state.
#[derive(Debug, Clone)]
pub struct SessionStore {
    session: String,
    events: Vec<StoredEvent>,
    partials: Partials,
    prompts: Vec<OpenPrompt>,
    turns: Turns,
    queue: Option<Vec<QueuedMessage>>,
    requests: Option<Vec<SessionRequest>>,
    actions: Vec<SessionAction>,
    first_message: Option<FirstMessage>,
    phase: Phase,
}

impl SessionStore {
    /// An empty store for one session. Watch it from [`after`](Self::after), which is 0.
    pub fn new(session: impl Into<String>) -> Self {
        SessionStore {
            session: session.into(),
            events: Vec::new(),
            partials: Partials::default(),
            prompts: Vec::new(),
            turns: Turns::default(),
            queue: None,
            requests: None,
            actions: Vec::new(),
            first_message: None,
            phase: Phase::CatchingUp,
        }
    }

    pub fn session(&self) -> &str {
        &self.session
    }

    /// The stored events from `seq` 1, with no gaps.
    pub fn events(&self) -> &[StoredEvent] {
        &self.events
    }

    /// The last `seq` the store has: where to watch from. 0 for none.
    pub fn after(&self) -> Seq {
        self.events.last().map_or(Seq(0), |event| event.seq)
    }

    /// The text that streams now, in the order the items started.
    pub fn partials(&self) -> &[Partial] {
        self.partials.items()
    }

    /// The prompts that wait on a person, in the order they opened.
    pub fn prompts(&self) -> &[OpenPrompt] {
        &self.prompts
    }

    /// Every turn the events tell of, in order.
    pub fn turns(&self) -> &[TurnSpan] {
        self.turns.spans()
    }

    /// The turn that runs now.
    pub fn current_turn(&self) -> Option<&Turn> {
        self.turns.current()
    }

    /// The messages that wait for their turn, the next one first. None: the server does not say.
    pub fn queue(&self) -> Option<&[QueuedMessage]> {
        self.queue.as_deref()
    }

    /// What the agent asks the person for beside its prompts, the oldest first. None: the server does not say.
    pub fn requests(&self) -> Option<&[SessionRequest]> {
        self.requests.as_deref()
    }

    /// What the agent changed in the app that can still be undone, the oldest first. An undo is gone after its `until`.
    pub fn actions(&self) -> &[SessionAction] {
        &self.actions
    }

    /// The message that the session starts with, until its first event is here. None also when the server does not say.
    pub fn first_message(&self) -> Option<&FirstMessage> {
        self.first_message.as_ref().filter(|_| self.events.is_empty())
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// The app watches the session again from [`after`](Self::after), such as after a reconnect. What the store
    /// shows stays until `sessionLive` replaces it.
    pub fn watch_again(&mut self) {
        self.phase = Phase::CatchingUp;
    }

    /// Drops the copy of the session: the server answered `seq_ahead`, or the person opened an ended session again.
    /// Watch from 0.
    pub fn reset(&mut self) {
        *self = SessionStore::new(std::mem::take(&mut self.session));
    }

    /// Applies one push of the session's subscription. A push that names another session changes nothing.
    pub fn apply(&mut self, push: SessionPush) -> Applied {
        if matches!(self.phase, Phase::Ended(_)) {
            return Applied::Unchanged;
        }
        match push {
            SessionPush::Events(page) if page.session == self.session => self.apply_events(page.events),
            SessionPush::Live(live) if live.session == self.session => self.apply_live(live),
            // Before `sessionLive` a delta has nothing to follow: `partials` will carry its text.
            SessionPush::Delta(push) if push.session == self.session && self.phase == Phase::Live => {
                changed(self.partials.apply(push.delta))
            }
            SessionPush::Queue(push) if push.session == self.session && self.phase == Phase::Live => {
                let queue = Some(push.queue);
                let differs = self.queue != queue;
                self.queue = queue;
                changed(differs)
            }
            SessionPush::Requests(push) if push.session == self.session && self.phase == Phase::Live => {
                let requests = Some(push.requests);
                let differs = self.requests != requests || self.actions != push.actions;
                self.requests = requests;
                self.actions = push.actions;
                changed(differs)
            }
            SessionPush::Lagged(lagged) if lagged.session.as_ref().is_none_or(|id| *id == self.session) => {
                self.phase = Phase::CatchingUp;
                Applied::WatchAgain
            }
            SessionPush::Ended(ended) => {
                self.reset();
                self.phase = Phase::Ended(Box::new(ended.error));
                Applied::Changed
            }
            SessionPush::Events(_)
            | SessionPush::Live(_)
            | SessionPush::Delta(_)
            | SessionPush::Queue(_)
            | SessionPush::Requests(_)
            | SessionPush::Lagged(_) => Applied::Unchanged,
        }
    }

    fn apply_events(&mut self, events: Vec<StoredEvent>) -> Applied {
        let mut applied = Applied::Unchanged;
        for event in events {
            let next = self.after().0 + 1;
            if event.seq.0 < next {
                continue;
            }
            if event.seq.0 > next {
                self.phase = Phase::CatchingUp;
                return Applied::WatchAgain;
            }
            self.read(&event);
            self.events.push(event);
            applied = Applied::Changed;
        }
        applied
    }

    /// What one new event says about the streaming text, the prompts and the turns.
    fn read(&mut self, stored: &StoredEvent) {
        let event = match &stored.event {
            EventBody::Known(event) => event,
            EventBody::Unknown(body) => return self.read_unknown(body, stored),
            EventBody::Omitted { .. } => return,
        };
        match &**event {
            WbEvent::Text { id, .. } | WbEvent::Thinking { id, .. } => self.partials.finish(id),
            WbEvent::Approval { request_id, .. }
            | WbEvent::Notice {
                kind: Some(NoticeKind::SignInWait { request_id, .. }),
                ..
            } => {
                // `sessionLive` can list the prompt before its event arrives. Its options are the server's own.
                if !self.prompts.iter().any(|prompt| prompt.request_id == *request_id) {
                    self.prompts.extend(OpenPrompt::from_event(event));
                }
            }
            WbEvent::ApprovalResolved { request_id, .. } => {
                self.prompts.retain(|prompt| prompt.request_id != *request_id);
            }
            WbEvent::TurnStart { turn_id } => {
                self.turns.start(turn_id, stored);
                // Its message is in the events now. `sessionQueue` can say so a moment later.
                if let Some(queue) = &mut self.queue {
                    queue.retain(|message| message.turn != *turn_id);
                }
            }
            WbEvent::TurnEnd {
                turn_id,
                status,
                cost_usd,
                error,
                ..
            } => {
                let state = turn_events::ended_as(*status);
                self.turns.end(turn_id, state, *cost_usd, error.clone(), stored);
                self.partials.end_turn();
            }
            _ => {}
        }
    }

    /// An event this version cannot read whole, such as an answer with a new `decision`. What it ends still ends:
    /// an event with a known `kind` names its prompt, its turn or its text in a field that stays.
    fn read_unknown(&mut self, body: &Value, stored: &StoredEvent) {
        let text = |field: &str| body.get(field).and_then(Value::as_str);
        match text("kind") {
            Some("text" | "thinking") => {
                if let Some(id) = text("id") {
                    self.partials.finish(id);
                }
            }
            Some("approvalResolved") => {
                if let Some(id) = text("requestId") {
                    self.prompts.retain(|prompt| prompt.request_id != id);
                }
            }
            Some("turnEnd") => {
                if let Some(id) = text("turnId") {
                    let state = TurnState::Other(text("status").unwrap_or_default().to_owned());
                    let cost = body.get("costUsd").and_then(Value::as_f64);
                    self.turns
                        .end(id, state, cost, text("error").map(str::to_owned), stored);
                }
                self.partials.end_turn();
            }
            _ => {}
        }
    }

    fn apply_live(&mut self, live: SessionLive) -> Applied {
        self.partials.replace(live.partials);
        self.prompts = live.prompts;
        self.turns.set_current(live.turn);
        self.queue = live.queue;
        self.requests = live.requests;
        self.actions = live.actions.unwrap_or_default();
        self.first_message = live.first_message.map(|first| *first);
        self.phase = Phase::Live;
        Applied::Changed
    }
}

fn changed(changed: bool) -> Applied {
    if changed { Applied::Changed } else { Applied::Unchanged }
}
