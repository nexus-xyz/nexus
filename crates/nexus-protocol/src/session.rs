//! What subscriptions push: a session's stored events, the end of its catch-up, streamed text, lag, and changes to
//! lists of rows.

use std::borrow::Cow;

use nexus_session_types::event::WbEvent;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

use crate::envelope::Push;
use crate::error::ErrorObject;
use crate::facts::TextKind;
use crate::first_message::FirstMessage;
use crate::open_enum;
use crate::requests::{SessionAction, SessionRequest, SessionRequests};
use crate::rows::{Org, Project, SessionRow};
use crate::turns::{OpenPrompt, Turn};
use crate::wire::{Seq, Time};

/// One stored event and its place in the session.
///
/// It never changes. A `tool` can come again as a new event, with the same `id` and its whole input: the later one counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StoredEvent {
    pub seq: Seq,
    /// When the engine stored it.
    pub at: Time,
    /// The turn it belongs to, when it is inside one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    /// The stored message that the event is part of, on a server that keeps a chat as messages. None: the message is not
    /// stored yet, such as for a tool that only started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    pub event: EventBody,
}

/// An event's content: `{"kind": …, …}`.
///
/// The kinds come from `nexus-session-types` ([`WbEvent`]). The server adds `omitted` for an event too large to keep.
/// A kind this version does not know stays a numbered event: show a short "unreadable" note and go on.
#[derive(Debug, Clone, PartialEq)]
pub enum EventBody {
    Known(Box<WbEvent>),
    /// The server could not send the event. Its content is gone from this answer.
    Omitted {
        bytes: u32,
        /// Why, in words for a person.
        reason: String,
    },
    /// A kind this version does not read, kept as it came.
    Unknown(Value),
}

impl Serialize for EventBody {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            EventBody::Known(event) => event.serialize(serializer),
            EventBody::Omitted { bytes, reason } => {
                json!({"kind": "omitted", "bytes": bytes, "reason": reason}).serialize(serializer)
            }
            EventBody::Unknown(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for EventBody {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.get("kind").and_then(Value::as_str) {
            None => Err(D::Error::custom("an event has a string `kind`")),
            Some("omitted") => {
                let bytes = value.get("bytes").and_then(Value::as_u64).unwrap_or(0);
                let reason = value.get("reason").and_then(Value::as_str).unwrap_or_default();
                Ok(EventBody::Omitted {
                    bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
                    reason: reason.to_owned(),
                })
            }
            Some(_) => Ok(match WbEvent::deserialize(&value) {
                Ok(event) => EventBody::Known(Box::new(event)),
                Err(_) => EventBody::Unknown(value),
            }),
        }
    }
}

impl JsonSchema for EventBody {
    fn schema_name() -> Cow<'static, str> {
        "EventBody".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "description": "An event's content. `kind` names it. The kinds are the session event types of nexus-session-types, plus `omitted` with its `bytes` and `reason`. Read an unknown kind as an unreadable event.",
            "required": ["kind"],
            "properties": {"kind": {"type": "string"}},
            "additionalProperties": true
        })
    }
}

/// `sessionEvents`: a page of stored events, in `seq` order with no gaps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionEvents {
    pub session: String,
    pub events: Vec<StoredEvent>,
}

/// `sessionLive`: the catch-up has ended. Live events and deltas follow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionLive {
    pub session: String,
    /// The last stored `seq` now.
    pub head: Seq,
    /// The text that streams now, each item's whole text so far.
    pub partials: Vec<Delta>,
    pub prompts: Vec<OpenPrompt>,
    pub turn: Option<Turn>,
    /// The messages that wait for their turn, the next one first. A server that sends it also sends `sessionQueue` when
    /// it changes. Absent: the server does not say, and the row's `queued` only counts them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<Vec<QueuedMessage>>,
    /// What the agent asks the person for beside its prompts, the oldest first. A server that sends it also sends
    /// `sessionRequests` when it changes. Absent: the server does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<SessionRequest>>,
    /// What the agent changed in the app that can still be undone. It comes with `requests`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<SessionAction>>,
    /// The message that the session starts with. Only while the session has no event, also after a start that failed.
    /// No push says that it is gone: drop it at the session's first event. Absent: there is none, or the server does
    /// not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<Box<FirstMessage>>,
}

/// A message that waits for its turn. Whoever may read the session may read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedMessage {
    /// The id its turn will have. `changeQueuedMessage` takes it as `message`.
    pub turn: String,
    pub text: String,
    /// It waits until a person lets it go: a person held it, or the turn before it was stopped or failed.
    pub held: bool,
    /// Who holds it, only while it is `held`, from a server with the `queueHeldBy` feature. A person's hold counts first.
    /// Resume lets go what the engine keeps. It leaves what a person holds, or a holder that the app does not know.
    #[serde(default, rename = "heldBy", skip_serializing_if = "Option::is_none")]
    pub held_by: Option<HeldBy>,
    /// Why the server could not start it, such as a limit that was reached. It is `held` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorObject>,
}

open_enum! {
    /// Who holds a message that waits.
    pub enum HeldBy {
        /// A person holds this one, such as while they edit it. It stays until a person ends that hold or sends it now.
        Person = "person",
        /// The server keeps it after a stop, a failure, a limit or a crash, until a person goes on.
        Engine = "engine",
    }
}

/// `sessionQueue`: the messages that wait changed. It carries all of them, as in `sessionLive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionQueue {
    pub session: String,
    pub queue: Vec<QueuedMessage>,
}

/// `sessionDelta`: streamed text of one item, before its final event. Deltas are never stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionDelta {
    pub session: String,
    pub delta: Delta,
}

/// Text of one item (an answer or a thinking block) before its final event, which carries the same `id`.
///
/// No `offset`: `text` is the whole text so far, or with empty `text`, the partial text goes away.
/// `offset` n: `text` follows the first n UTF-16 units of the text so far, and anything after them drops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Delta {
    pub id: String,
    pub text: String,
    /// In UTF-16 code units: the length of a JavaScript string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    /// The sub-agent's tool call the text belongs to. Absent: the main answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Whether it is an answer or the agent's thinking. Absent: the server does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TextKind>,
}

/// `lagged`: the server ended this subscription because the app fell behind. Watch again from `after`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Lagged {
    /// The session, for a subscription to one session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The last `seq` that reached the app on this `watchSession` subscription. A list watches again from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Seq>,
    /// The terminal, for a `watchTerminal` subscription. Watch it again from the app's own cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

/// `subscriptionEnded`: the server ended one subscription and keeps the connection open. Drop its state, and do
/// not watch again unless the person asks. Codes: `access_revoked`, `session_deleted`, and any code an app does not
/// know.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SubscriptionEnded {
    pub error: ErrorObject,
}

/// Everything a `watchSession` subscription pushes, read into its type.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionPush {
    Events(SessionEvents),
    Live(SessionLive),
    Delta(SessionDelta),
    Queue(SessionQueue),
    Requests(SessionRequests),
    Lagged(Lagged),
    Ended(SubscriptionEnded),
}

impl SessionPush {
    /// Reads a push. `None`: a push this version does not know, which an app ignores.
    pub fn read(push: Push) -> Result<Option<Self>, serde_json::Error> {
        let payload = push.payload;
        Ok(Some(match push.event.as_str() {
            "sessionEvents" => SessionPush::Events(serde_json::from_value(payload)?),
            "sessionLive" => SessionPush::Live(serde_json::from_value(payload)?),
            "sessionDelta" => SessionPush::Delta(serde_json::from_value(payload)?),
            "sessionQueue" => SessionPush::Queue(serde_json::from_value(payload)?),
            "sessionRequests" => SessionPush::Requests(serde_json::from_value(payload)?),
            "lagged" => SessionPush::Lagged(serde_json::from_value(payload)?),
            "subscriptionEnded" => SessionPush::Ended(serde_json::from_value(payload)?),
            _ => return Ok(None),
        }))
    }
}

/// `sessionsChanged`: the first pushes carry `reset` and the whole list, in pages, with `more` until the last page.
/// Later pushes carry `rows` to add or replace and `removed` ids. A removed session is not in this list now. That is no
/// proof that it was deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionsChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub rows: Vec<SessionRow>,
    #[serde(default)]
    pub removed: Vec<String>,
    /// The server has a sign-in and does not know yet whose it is, so sessions of that person can be missing.
    /// Each push says it anew. Only from a server with the `sessionsByPerson` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person_unknown: bool,
}

/// `accountChanged`: organizations and projects, in the same way as `sessionsChanged`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub orgs: Vec<Org>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub removed_orgs: Vec<String>,
    #[serde(default)]
    pub removed_projects: Vec<String>,
}

/// `uiRequest`: work that needs a screen and a person. One of the owner's Nexus apps that listed the feature gets it,
/// and answers with `answerUiRequest`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UiRequest {
    /// The open prompt's `requestId`, when the work waits for a person. `browser`, `video` and `window` open no prompt. An app that connects while the request waits gets it with the same `id`.
    pub id: String,
    /// The session whose agent asks. Absent: the request belongs to no session, such as a new app that wants to connect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub feature: crate::hello::Feature,
    pub command: String,
    #[serde(default)]
    pub args: Value,
}
