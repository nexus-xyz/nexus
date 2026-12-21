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
    /// What it does, in a sentence or two: the spec's table prints it.
    pub summary: &'static str,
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
        $(#[doc = $summary:literal])+
        $ty:ident = $name:literal ($args:ty => $answer:ty) {
            scope: $scope:expr, level: $level:ident, servers: $servers:ident, feature: $feature:expr,
            changes_state: $changes:literal, pushes: [$($push:literal),*] $(,)?
        }
    )+) => {
        $(
            $(#[doc = $summary])+
            #[derive(Debug, Clone, Copy)]
            pub struct $ty;

            impl Operation for $ty {
                type Args = $args;
                type Answer = $answer;
                const INFO: OpInfo = OpInfo {
                    name: $name,
                    summary: concat!($($summary),+).trim_ascii(),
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
    /// Answers `{now}`.
    Ping = "ping" (Empty => PingAnswer) {
        scope: None, level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Puts a new token on a live connection.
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
    /// The projects the person can see.
    ListProjects = "listProjects" (ListProjectsArgs => ListProjectsAnswer) {
        scope: Some("projects.use"), level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Organizations and projects, then each change.
    WatchAccount = "watchAccount" (Empty => WatchAnswer) {
        scope: Some("org.read"), level: Beta, servers: Gateway, feature: ACCOUNT, changes_state: false,
        pushes: ["accountChanged", "lagged", "subscriptionEnded"]
    }
    /// A page of session rows.
    ListSessions = "listSessions" (ListSessionsArgs => ListSessionsAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The same rows, then each change.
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
    /// A turn's state and result. It can wait for the turn's end.
    GetTurn = "getTurn" (GetTurnArgs => crate::turns::Turn) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The agents and models the person can pick.
    ListModels = "listModels" (Empty => ListModelsAnswer) {
        scope: Some("models.use"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Sends a message. It starts a turn, or waits in the queue.
    SendSessionMessage = "sendSessionMessage" (SendSessionMessageArgs => SendSessionMessageAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Edits, moves, holds, sends now or cancels a queued message.
    ChangeQueuedMessage = "changeQueuedMessage" (ChangeQueuedMessageArgs => Empty) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Answers an open prompt.
    AnswerSessionPrompt = "answerSessionPrompt" (AnswerSessionPromptArgs => Empty) {
        scope: Some("sessions.decide"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Stops the running turn. The session stays open.
    InterruptSession = "interruptSession" (SessionCommandArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Changes the agent, the model, the effort or the mode.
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
    /// Starts a session from an intent.
    // Beta until the start flow's types land. The spec makes it stable, with an intent that these arguments do not
    // cover yet and an answer of `{row, start}`. Stable freezes a shape, so it waits for that one.
    CreateSession = "createSession" (CreateSessionArgs => CreateSessionAnswer) {
        scope: Some("sessions.start"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Ends a session. It stays readable.
    StopSession = "stopSession" (SessionCommandArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Renames, archives or unarchives a session.
    UpdateSession = "updateSession" (UpdateSessionArgs => RowAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Deletes a session and its events.
    DeleteSession = "deleteSession" (SessionCommandArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// The action catalog this server offers.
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

/// Operations whose level is lower for now than the spec's, with the spec's level. Each has a shape that is not the
/// spec's yet, and a stable shape cannot change. `protocol.json` calls the spec's level `becomes`.
pub const BECOMES: &[(&str, Level)] = &[("createSession", Level::Stable)];

/// An operation the spec names that has no types yet. Servers answer `unknown_call` to it. The slice that builds it
/// moves its row to [`TABLE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedOp {
    pub name: &'static str,
    /// The operation before it in the spec's order, from [`TABLE`] or earlier in [`PLANNED`].
    pub after: &'static str,
    pub summary: &'static str,
    pub scope: Option<&'static str>,
    pub level: Level,
    pub servers: Servers,
    pub feature: Option<&'static str>,
}

const WORKSPACE: Option<&str> = Some("workspace");
const TERMINALS: Option<&str> = Some("terminals");

/// The operations the spec names that have no types yet.
pub const PLANNED: &[PlannedOp] = &[
    PlannedOp {
        name: "listSessionTools",
        after: "getTurn",
        summary: "The agent's tools, and what each needs from an app.",
        scope: Some("sessions.read"),
        level: Level::Beta,
        servers: Servers::Engine,
        feature: SESSIONS,
    },
    PlannedOp {
        name: "resolveSessionStart",
        after: "uploadAttachment",
        summary: "The start for an intent, and the values this caller may pick. Changes nothing.",
        scope: Some("sessions.start"),
        level: Level::Stable,
        servers: Servers::Both,
        feature: SESSIONS,
    },
    PlannedOp {
        name: "signInEngine",
        after: "answerUiRequest",
        summary: "Signs the local engine in to an account.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Engine,
        feature: None,
    },
    PlannedOp {
        name: "listSessionFiles",
        after: "signInEngine",
        summary: "A page of the entries in a folder.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "searchSessionFiles",
        after: "listSessionFiles",
        summary: "Finds files by name, or lines by text.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "readSessionFile",
        after: "searchSessionFiles",
        summary: "Reads a file or a range, with its `sha256`.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "writeSessionFile",
        after: "readSessionFile",
        summary: "Writes a file, if it still has the `sha256` the app read.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "getSessionChanges",
        after: "writeSessionFile",
        summary: "The changed files against a turn, the base or `HEAD`.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "getSessionDiff",
        after: "getSessionChanges",
        summary: "One file's changes, as hunks.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "watchSessionChanges",
        after: "getSessionDiff",
        summary: "The changed files, then the list again on each change.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "getSessionGit",
        after: "watchSessionChanges",
        summary: "Branch, upstream, ahead and behind, uncommitted changes, commits and pull requests.",
        scope: Some("workspace.read"),
        level: Level::Beta,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "runSessionGit",
        after: "getSessionGit",
        summary: "Commits, fetches, pulls, creates a branch or switches branch.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: WORKSPACE,
    },
    PlannedOp {
        name: "listTerminals",
        after: "runSessionGit",
        summary: "The session's terminals: the person's shells and the shared commands.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "openTerminal",
        after: "listTerminals",
        summary: "Opens a shell in the session's folder, at a size.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "watchTerminal",
        after: "openTerminal",
        summary: "Output after a byte cursor, then live output.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "writeTerminal",
        after: "watchTerminal",
        summary: "Sends input.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "resizeTerminal",
        after: "writeTerminal",
        summary: "Changes the size.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "closeTerminal",
        after: "resizeTerminal",
        summary: "Hangs up a shell and ends its processes.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
    PlannedOp {
        name: "changeTerminal",
        after: "closeTerminal",
        summary: "Runs, stops, takes, returns, shares, hides, declines or renames a shared command.",
        scope: None,
        level: Level::Internal,
        servers: Servers::Both,
        feature: TERMINALS,
    },
];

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
