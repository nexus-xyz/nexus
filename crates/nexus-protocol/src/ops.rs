//! The operation table: each operation's name, arguments, answer, scope, level, servers and pushes.
//! Names are Gateway's `operationId`s: where a REST twin exists, it has the same name.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::args::*;

/// One operation, as a type: `ops::SendSessionMessage` and its argument and answer types.
pub trait Operation {
    type Args: Serialize + DeserializeOwned + JsonSchema;
    type Answer: Serialize + DeserializeOwned + JsonSchema;
    const INFO: OpInfo;
}

/// What the table says about one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpInfo {
    pub name: &'static str,
    /// The OAuth scope a third-party token needs. `None`: no scope.
    pub scope: Option<&'static str>,
    pub level: Level,
    pub servers: Servers,
    /// The server feature that offers it. `None`: every server offers it.
    pub feature: Option<&'static str>,
    /// It changes state, so its `args` carry an `idempotencyKey`.
    pub changes_state: bool,
    /// The pushes its subscription sends. Empty for a plain call.
    pub pushes: &'static [&'static str],
}

/// How an operation may change ([`docs/openapi/DEPRECATION.md`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Follows the deprecation policy.
    Stable,
    /// Can change with 30 days' notice.
    Beta,
    /// Nexus apps only. A third-party token gets `client_scope`.
    Internal,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Stable => "stable",
            Level::Beta => "beta",
            Level::Internal => "internal",
        }
    }
}

/// Which servers offer an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Servers {
    Both,
    Gateway,
    Engine,
}

impl Servers {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Servers::Both => &["gateway", "engine"],
            Servers::Gateway => &["gateway"],
            Servers::Engine => &["engine"],
        }
    }
}

/// Writes one schema into a generator and answers it, or a reference to it.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// One row of [`TABLE`] with its schemas: what `protocol.json` lists.
#[derive(Debug, Clone, Copy)]
pub struct OpEntry {
    pub info: OpInfo,
    pub args: SchemaFn,
    pub answer: SchemaFn,
}

macro_rules! operations {
    ($(
        $(#[$meta:meta])*
        $ty:ident = $name:literal ($args:ty => $answer:ty) {
            scope: $scope:expr, level: $level:ident, servers: $servers:ident, feature: $feature:expr,
            changes_state: $changes:literal, pushes: [$($push:literal),*] $(,)?
        }
    )+) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Copy)]
            pub struct $ty;

            impl Operation for $ty {
                type Args = $args;
                type Answer = $answer;
                const INFO: OpInfo = OpInfo {
                    name: $name,
                    scope: $scope,
                    level: Level::$level,
                    servers: Servers::$servers,
                    feature: $feature,
                    changes_state: $changes,
                    pushes: &[$($push),*],
                };
            }
        )+

        /// Every operation, in the spec's order.
        pub const TABLE: &[OpEntry] = &[$(
            OpEntry {
                info: <$ty as Operation>::INFO,
                args: |generator| generator.subschema_for::<$args>(),
                answer: |generator| generator.subschema_for::<$answer>(),
            },
        )+];
    };
}

const SESSIONS: Option<&str> = Some("sessions");
const ACCOUNT: Option<&str> = Some("account");
const ACTIONS: Option<&str> = Some("actions");

operations! {
    /// Answers the server's clock. Use it to test a quiet connection.
    Ping = "ping" (Empty => PingAnswer) {
        scope: None, level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Puts a new token for the same person on a live connection.
    RefreshAuth = "refreshAuth" (RefreshAuthArgs => RefreshAuthAnswer) {
        scope: None, level: Stable, servers: Gateway, feature: None, changes_state: false, pushes: []
    }
    /// Ends a subscription.
    Unwatch = "unwatch" (UnwatchArgs => Empty) {
        scope: None, level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// The person and their current organization.
    Whoami = "whoami" (Empty => WhoamiAnswer) {
        scope: None, level: Stable, servers: Gateway, feature: ACCOUNT, changes_state: false, pushes: []
    }
    /// The person's organizations.
    ListOrgs = "listOrgs" (Empty => ListOrgsAnswer) {
        scope: Some("org.read"), level: Stable, servers: Gateway, feature: ACCOUNT, changes_state: false, pushes: []
    }
    /// The projects the person can see. The engine lists its local projects.
    ListProjects = "listProjects" (ListProjectsArgs => ListProjectsAnswer) {
        scope: Some("projects.use"), level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Organizations and projects, then each change to them.
    WatchAccount = "watchAccount" (Empty => WatchAnswer) {
        scope: Some("org.read"), level: Beta, servers: Gateway, feature: ACCOUNT, changes_state: false,
        pushes: ["accountChanged", "lagged", "subscriptionEnded"]
    }
    /// A page of session rows, filtered by project, state or archive.
    ListSessions = "listSessions" (ListSessionsArgs => ListSessionsAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The same rows, then each change to them.
    WatchSessions = "watchSessions" (WatchSessionsArgs => WatchAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false,
        pushes: ["sessionsChanged", "lagged", "subscriptionEnded"]
    }
    /// One row, its open prompts and its current turn.
    GetSession = "getSession" (SessionArgs => GetSessionAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// A page of stored events after a `seq`.
    ListSessionEvents = "listSessionEvents" (ListSessionEventsArgs => ListSessionEventsAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Events after a `seq`, then live events and deltas.
    WatchSession = "watchSession" (WatchSessionArgs => WatchSessionAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false,
        pushes: ["sessionEvents", "sessionLive", "sessionDelta", "lagged", "subscriptionEnded"]
    }
    /// A turn's state and its result.
    GetTurn = "getTurn" (GetTurnArgs => crate::turns::Turn) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The agents and models the person can pick.
    ListModels = "listModels" (Empty => ListModelsAnswer) {
        scope: Some("models.use"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Sends a message. It starts a turn, or it waits in the queue.
    SendSessionMessage = "sendSessionMessage" (SendSessionMessageArgs => SendSessionMessageAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Edits, moves, holds, sends now or cancels a queued message.
    ChangeQueuedMessage = "changeQueuedMessage" (ChangeQueuedMessageArgs => Empty) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Answers an open prompt, such as an approval. The first answer wins.
    AnswerSessionPrompt = "answerSessionPrompt" (AnswerSessionPromptArgs => Empty) {
        scope: Some("sessions.decide"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Stops the running turn. The session stays open.
    InterruptSession = "interruptSession" (SessionCommandArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Changes the agent, the model, the effort, the mode or fast mode.
    ConfigureSession = "configureSession" (ConfigureSessionArgs => RowAnswer) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Goes back to an earlier message.
    RewindSession = "rewindSession" (RewindSessionArgs => Empty) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Uploads a file in chunks, for a later message.
    UploadAttachment = "uploadAttachment" (UploadAttachmentArgs => UploadAttachmentAnswer) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Starts a session.
    // Beta until the start flow's types land. The spec makes it stable, with an intent that these arguments do not
    // cover yet and an answer of `{row, start}`. Stable freezes a shape, so it waits for that one.
    CreateSession = "createSession" (CreateSessionArgs => CreateSessionAnswer) {
        scope: Some("sessions.start"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Ends a session. A stopped session can be read but runs no more.
    StopSession = "stopSession" (SessionCommandArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Renames, names, archives, pins, settles or snoozes a session, or sets if it continues at a limit's reset.
    UpdateSession = "updateSession" (UpdateSessionArgs => RowAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Deletes a session and its events.
    DeleteSession = "deleteSession" (SessionCommandArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// The app action catalog this server offers.
    ListAppActions = "listAppActions" (Empty => ListAppActionsAnswer) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: false, pushes: []
    }
    /// Runs one action.
    RunAppAction = "runAppAction" (RunAppActionArgs => RunAppActionAnswer) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: true, pushes: []
    }
    /// Undoes a reversible action.
    UndoAppAction = "undoAppAction" (UndoAppActionArgs => Empty) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: true, pushes: []
    }
    /// Answers a request that the server sent to this app.
    AnswerUiRequest = "answerUiRequest" (AnswerUiRequestArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: None, changes_state: false, pushes: []
    }
}

/// The pushes, with their payload schemas.
pub const PUSHES: &[(&str, SchemaFn)] = &[
    ("sessionEvents", |g| g.subschema_for::<crate::session::SessionEvents>()),
    ("sessionLive", |g| g.subschema_for::<crate::session::SessionLive>()),
    ("sessionDelta", |g| g.subschema_for::<crate::session::SessionDelta>()),
    ("lagged", |g| g.subschema_for::<crate::session::Lagged>()),
    ("subscriptionEnded", |g| {
        g.subschema_for::<crate::session::SubscriptionEnded>()
    }),
    ("sessionsChanged", |g| {
        g.subschema_for::<crate::session::SessionsChanged>()
    }),
    ("accountChanged", |g| {
        g.subschema_for::<crate::session::AccountChanged>()
    }),
    ("uiRequest", |g| g.subschema_for::<crate::session::UiRequest>()),
];

/// The table's row for an operation name.
pub fn find(name: &str) -> Option<&'static OpEntry> {
    TABLE.iter().find(|entry| entry.info.name == name)
}
