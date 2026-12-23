//! One session on screen: its state in words, the rows of its transcript and the replies that stream now, held back by
//! the person's "Show replies" choice.
//!
//! [`SessionView`] follows a session store. Call [`SessionView::update`] after each change, draw, then draw again at
//! [`Streaming::wake_at`]. Every [`Input`] comes from the store, so an app with its own store can use the same rules.

use nexus_protocol::rows::SessionRow;
use nexus_protocol::session::{EventBody, StoredEvent};
use nexus_protocol::turns::TurnState;
use nexus_protocol::wire::Seq;
use nexus_session_store::{Phase, SessionStore};
use nexus_session_types::event::{TaskStatus, WbEvent};
use nexus_session_types::reply_reveal::{ReplyStreaming, Reveal};

/// What the view reads from a session's store.
#[derive(Debug, Clone, Default)]
pub struct Input<'a> {
    /// The stored events, in order.
    pub events: &'a [StoredEvent],
    /// The text that streams now, each item's whole text, in the order the items started.
    pub partials: Vec<Draft<'a>>,
    /// How many prompts wait on a person.
    pub prompts: usize,
    /// The latest turn: its state, and why it failed.
    pub turn: Option<(&'a TurnState, Option<&'a str>)>,
    /// Why the server ended the subscription.
    pub ended: Option<&'a str>,
}

impl<'a> From<&'a SessionStore> for Input<'a> {
    fn from(store: &'a SessionStore) -> Self {
        let draft = |partial: &'a nexus_session_store::Partial| Draft {
            id: &partial.id,
            parent: partial.parent.as_deref(),
            text: &partial.text,
        };
        Input {
            events: store.events(),
            partials: store.partials().iter().map(draft).collect(),
            prompts: store.prompts().len(),
            turn: store.turns().last().map(|turn| (&turn.state, turn.error.as_deref())),
            ended: match store.phase() {
                Phase::Ended(error) => Some(&error.message),
                Phase::CatchingUp | Phase::Live => None,
            },
        }
    }
}

/// The text of one item that streams: an answer or a thinking block, before its final event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Draft<'a> {
    /// The id its final event will carry.
    pub id: &'a str,
    /// The sub-agent's tool call it goes under. None: it goes last, in the main answer.
    pub parent: Option<&'a str>,
    pub text: &'a str,
}

/// The replies that stream, as much as shows now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Streaming<'a> {
    /// In the order they started. An item with nothing to show yet is not here.
    pub drafts: Vec<Draft<'a>>,
    /// When more shows with no new text. None: nothing waits on a clock.
    pub wake_at: Option<u64>,
}

/// Holds back the replies that stream. Times are milliseconds on any clock that only moves forward.
#[derive(Debug, Clone, Default)]
pub struct SessionView {
    held: Vec<Held>,
    /// The last event already read.
    read: Seq,
}

#[derive(Debug, Clone)]
struct Held {
    id: String,
    parent: Option<String>,
    reveal: Reveal,
}

impl Held {
    fn is(&self, draft: &Draft<'_>) -> bool {
        self.id == draft.id && self.parent.as_deref() == draft.parent
    }
}

impl SessionView {
    /// The store changed.
    pub fn update(&mut self, input: &Input<'_>, mode: ReplyStreaming, now: u64) {
        let mut before = std::mem::take(&mut self.held);
        // What streamed before this change, and what started with it.
        let (mut streamed, mut started) = (Vec::new(), Vec::new());
        for (place, draft) in input.partials.iter().enumerate() {
            if let Some(at) = before.iter().position(|held| held.is(draft)) {
                let mut held = before.swap_remove(at);
                // A change elsewhere in the session does not restart the reply's clock.
                if held.reveal.text() != draft.text {
                    held.reveal.push(mode, draft.text, now);
                }
                streamed.push((place, held));
            } else {
                let mut held = Held {
                    id: draft.id.to_owned(),
                    parent: draft.parent.map(str::to_owned),
                    reveal: Reveal::default(),
                };
                held.reveal.push(mode, draft.text, now);
                started.push((place, held));
            }
        }
        // An item left in `before` is no longer listed: its final event is in the store, and shows all its text.

        // Only what streamed before these events can end with them.
        if !streamed.is_empty() {
            let new = input.events.partition_point(|event| event.seq <= self.read);
            for ended in input.events[new..].iter().filter_map(|event| Ended::of(&event.event)) {
                for (_, held) in streamed.iter_mut().filter(|(_, held)| ended.covers(held)) {
                    held.reveal.end(now);
                }
            }
        }
        self.read = input.events.last().map_or(Seq(0), |event| event.seq);

        streamed.append(&mut started);
        streamed.sort_by_key(|(place, _)| *place);
        self.held = streamed.into_iter().map(|(_, held)| held).collect();
    }

    /// The person stopped the run: what streamed shows in full, and no wait goes on.
    pub fn stop(&mut self, now: u64) {
        for held in &mut self.held {
            held.reveal.end(now);
        }
    }

    /// What shows of the replies at `now`.
    pub fn streaming(&self, now: u64) -> Streaming<'_> {
        let mut streaming = Streaming {
            drafts: Vec::new(),
            wake_at: None,
        };
        for held in &self.held {
            let shown = held.reveal.view(now);
            streaming.wake_at = match (streaming.wake_at, shown.wake_at) {
                (Some(one), Some(other)) => Some(one.min(other)),
                (one, other) => one.or(other),
            };
            if !shown.text.is_empty() {
                streaming.drafts.push(Draft {
                    id: &held.id,
                    parent: held.parent.as_deref(),
                    text: shown.text,
                });
            }
        }
        streaming
    }
}

/// The items an event ends with no final event of their own.
enum Ended<'a> {
    /// The run failed or started over.
    All,
    /// The sub-agent behind this tool call is done.
    Child(&'a str),
}

impl<'a> Ended<'a> {
    fn of(event: &'a EventBody) -> Option<Self> {
        let EventBody::Known(event) = event else { return None };
        match &**event {
            WbEvent::Error { .. } | WbEvent::Session { .. } => Some(Ended::All),
            WbEvent::Task {
                tool_use_id: Some(call),
                status: TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped,
                ..
            } => Some(Ended::Child(call)),
            _ => None,
        }
    }

    fn covers(&self, held: &Held) -> bool {
        match self {
            Ended::All => true,
            Ended::Child(call) => held.parent.as_deref() == Some(call),
        }
    }
}

/// The session's state, for its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status<'a> {
    /// The server ended the subscription, and says why.
    Ended(&'a str),
    NeedsYou,
    Working,
    /// The last turn failed, and why when it says.
    Failed(Option<&'a str>),
    /// The person stopped the last turn.
    Stopped,
    Idle,
}

impl<'a> Status<'a> {
    pub fn of(input: &Input<'a>) -> Status<'a> {
        if let Some(why) = input.ended {
            return Status::Ended(why);
        }
        if input.prompts > 0 {
            return Status::NeedsYou;
        }
        match input.turn {
            Some((TurnState::Running, _)) => Status::Working,
            Some((TurnState::Failed, why)) => Status::Failed(why),
            Some((TurnState::Interrupted, _)) => Status::Stopped,
            _ => Status::Idle,
        }
    }

    /// The state in words. None at rest.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Status::Ended(_) => Some("Disconnected"),
            Status::NeedsYou => Some("Needs you"),
            Status::Working => Some("Working"),
            Status::Failed(_) => Some("Failed"),
            Status::Stopped => Some("Stopped"),
            Status::Idle => None,
        }
    }

    /// The reason, for a person.
    pub fn detail(self) -> Option<&'a str> {
        match self {
            Status::Ended(why) => Some(why),
            Status::Failed(why) => why,
            Status::NeedsYou | Status::Working | Status::Stopped | Status::Idle => None,
        }
    }
}

/// The agent's settings in force, for the pickers of the composer. `configureSession` changes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings<'a> {
    pub model: Setting<'a>,
    pub effort: Setting<'a>,
    pub mode: Setting<'a>,
    /// Whether fast mode is on. None: the session cannot have it, so show no switch.
    pub fast: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting<'a> {
    Is(&'a str),
    /// The agent's own default, or the model's.
    Default,
    /// An older server does not say. Show no choice as the current one.
    Unknown,
}

impl<'a> Settings<'a> {
    pub fn of(row: &'a SessionRow) -> Settings<'a> {
        // A server that says the mode also says the effort, so none is the model's default.
        let no_effort = if row.mode.is_some() {
            Setting::Default
        } else {
            Setting::Unknown
        };
        Settings {
            model: row.model.as_deref().map_or(Setting::Default, Setting::Is),
            effort: row.effort.as_deref().map_or(no_effort, Setting::Is),
            mode: row.mode.as_deref().map_or(Setting::Unknown, Setting::Is),
            fast: row.fast,
        }
    }
}

/// A stored event as a row of the transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum Row<'a> {
    Event(&'a WbEvent),
    /// The event cannot show. The note says so in its place, so the transcript has no silent hole.
    Note(String),
}

impl<'a> Row<'a> {
    pub fn of(event: &'a StoredEvent) -> Row<'a> {
        match &event.event {
            EventBody::Known(event) => Row::Event(event),
            EventBody::Omitted { bytes, reason } => Row::Note(
                format!("Nexus left out this step ({}). {reason}", size(*bytes))
                    .trim_end()
                    .to_owned(),
            ),
            EventBody::Unknown(_) => Row::Note("This version of Nexus cannot show this step.".to_owned()),
        }
    }
}

fn size(bytes: u32) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => format!("{} MB", bytes / 1_048_576),
    }
}
