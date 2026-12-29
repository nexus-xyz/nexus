//! Each operation's arguments and answer. A call that changes state carries `idempotencyKey`: a string the app
//! makes, unique per person for 24 hours. The same key with the same arguments gets the first answer again.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::envelope::SubId;
use crate::hello::Feature;
use crate::open_enum;
use crate::rows::{AgentModels, Org, Person, Project, SessionRow, SessionState};
use crate::session::{EventBody, StoredEvent};
use crate::turns::{Decision, OpenPrompt, Turn};
use crate::wire::{Seq, Time, Token};

/// No fields: `{}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Empty {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PingAnswer {
    pub now: Time,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RefreshAuthArgs {
    pub token: Token,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshAuthAnswer {
    pub expires_at: Option<Time>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnwatchArgs {
    pub sub: SubId,
}

/// The answer to every `watch…` call: the new subscription's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchAnswer {
    pub sub: SubId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WhoamiAnswer {
    pub person: Person,
    pub org: Option<Org>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListOrgsAnswer {
    pub orgs: Vec<Org>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListProjectsArgs {
    /// Only this organization's projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    /// `true`: only archived projects. Absent: only projects not archived. Only for a server with the `projects`
    /// feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListProjectsAnswer {
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddProjectArgs {
    /// The folder's full path on the engine's computer. `~` stands for the person's home folder.
    pub folder: String,
    /// The person picked this folder themselves, so the engine trusts it unless they said no before. Absent: it asks,
    /// as for any folder. An app never sets it for a folder that an agent named. The engine takes it only from an app
    /// on its own computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picked: bool,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectAnswer {
    pub project: Project,
}

/// Whose account the engine works for from now on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignInEngineArgs {
    /// Gateway's address, such as `https://gateway.example.com`.
    pub gateway: String,
    /// The person's Gateway token. The engine keeps it in memory only, unless `keep` is true.
    pub token: Token,
    /// The organization's slug, or its id when it has no slug. New sessions belong to it.
    pub org: String,
    /// The engine also saves the sign-in in the computer's credential store, and signs in with it when it starts.
    /// It then forgets an earlier one, as it does with every sign-in. Only for a server with the `keepSignIn` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    /// Who the person is, in a word that stays the same in each of their organizations, such as Gateway's id of the user.
    /// When the engine worked for someone else, or does not know for whom, every agent of a session that belongs to an
    /// account stops first. Absent: no agent stops. It is only a hint for whom to stop, and gives no right. Only for a server with the `signOutStopsAgents` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

/// What a sign-in or a sign-out left undone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignInAnswer {
    /// What the store did not do, for the person. Absent: everything was done. The call itself had its effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_error: Option<String>,
    /// The error code that goes with `storeError`, when there is something to do about it: `store_unreadable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_error_code: Option<String>,
    /// The sessions whose agent, or something it left running, did not end in time. The call still had its
    /// effect, and the engine goes on trying.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub still_running: Vec<String>,
}

/// Which rows a list or a watch covers. Every filter is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchSessionsArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Only rows in these states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state: Vec<SessionState>,
    /// `true`: only archived rows. `false`: only rows not archived. Absent: both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// Each row has its `details`. Only for a server with the `sessionDetails` feature, or in a list with `within`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub details: bool,
    /// Only this session and every one below it, each with its `parent`. Only for a server with the `nestedSessions`
    /// feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionsArgs {
    #[serde(flatten)]
    pub filter: WatchSessionsArgs,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListSessionsAnswer {
    pub rows: Vec<SessionRow>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// The server has a sign-in and does not know yet whose it is, so sessions of that person can be missing. Only from a
    /// server with the `sessionsByPerson` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person_unknown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionArgs {
    pub session: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetSessionAnswer {
    pub row: SessionRow,
    pub prompts: Vec<OpenPrompt>,
    pub turn: Option<Turn>,
    /// What the agent asks the person for beside its prompts, as in `sessionLive`. Absent: the server does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<crate::requests::SessionRequest>>,
    /// What the agent changed in the app that can still be undone, as in `sessionLive`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<crate::requests::SessionAction>>,
    /// The message that the session starts with, while it has no event, as in `sessionLive`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<crate::first_message::FirstMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionEventsArgs {
    pub session: String,
    /// The last `seq` the app has, or 0 for none.
    #[serde(default)]
    pub after: Seq,
    /// At most 100 events, and at most 512 KiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionEventsAnswer {
    pub events: Vec<StoredEvent>,
    /// The session's last stored `seq`.
    pub head: Seq,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchSessionArgs {
    pub session: String,
    /// The last `seq` the app has, or 0 for none. Above the session's last `seq`: `seq_ahead`.
    #[serde(default)]
    pub after: Seq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchSessionAnswer {
    pub sub: SubId,
    /// The session's last stored `seq` when the watch began.
    pub head: Seq,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetTurnArgs {
    pub session: String,
    pub turn: String,
    /// Where the page of `result.text` starts, in UTF-16 units: the last answer's `nextOffset`. Absent: 0.
    /// Past the text's end, or inside a character: `invalid_request`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    /// Answer when the turn ends or this time passes, up to `limits.turnWaitMs`. Absent: answer now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionToolsArgs {
    pub session: String,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most `limits.tools`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSessionToolsAnswer {
    pub tools: Vec<SessionTool>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One tool the session's agent can call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionTool {
    pub name: String,
    /// What it does, in the tool's own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MCP server it comes from. Absent: Nexus's own tool, or the agent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The app features it needs. Empty: it runs with no app.
    pub requires: Vec<Feature>,
    /// Every feature it needs is there now: a connected app offers it.
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListModelsAnswer {
    pub agents: Vec<AgentModels>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendSessionMessageArgs {
    pub session: String,
    pub text: String,
    /// Attachments from `uploadAttachment`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// The turn's id, when Gateway gave the message one while the person's computer was offline. Only Gateway sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    /// A chat: the slug of the team that pays for the answer. Absent: the person's default.
    /// Only for a server with the `chatSettings` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// A chat: whether the model may search the web, from this message's turn on. Absent: as it is.
    /// Only for a server with the `chatSettings` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_search: Option<bool>,
    /// When the message reaches the agent while a turn runs. Absent: `wait`.
    /// Only for a server with the `messageDelivery` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<MessageDelivery>,
    pub idempotency_key: String,
}

open_enum! {
    /// When a message reaches the agent. With no turn that runs, both start one.
    pub enum MessageDelivery {
        /// It joins the turn that runs, at the agent's next step. It waits instead when the agent cannot take it then.
        Steer = "steer",
        /// It waits in the queue for the end of the turn that runs.
        Wait = "wait",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SendSessionMessageAnswer {
    /// The id the message's turn has, or will have.
    pub turn: String,
    /// The message waits in the queue. `false`: it started a turn, or joined the one that runs.
    pub queued: bool,
    /// Its place in the queue, from 1, when it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeQueuedMessageArgs {
    pub session: String,
    /// The queued message: its `turn` from `sendSessionMessage`.
    pub message: String,
    pub change: QueueChange,
    pub idempotency_key: String,
}

/// What to do to a queued message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum QueueChange {
    Edit {
        text: String,
        /// The `attachment` ids of uploads to add to the message. It keeps the ones it has.
        /// Only for a server with the `sessionLifecycle` feature.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<String>,
    },
    Move {
        position: u32,
    },
    Hold {
        held: bool,
    },
    SendNow,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerSessionPromptArgs {
    pub session: String,
    pub request_id: String,
    pub decision: Decision,
    /// Words for the agent, such as why the person said no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// What the person answered, when the agent asked questions. Each key is the question's `id`, or its text when it
    /// has none. Each value lists the choices, or the person's own words. Every question needs an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<BTreeMap<String, Vec<String>>>,
    pub idempotency_key: String,
}

/// A command on one session, with no other argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionCommandArgs {
    pub session: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopSessionArgs {
    pub session: String,
    /// The agent starts again with the next message, and the session's log says so.
    /// Only for a server with the `sessionLifecycle` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<bool>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSessionArgs {
    pub session: String,
    /// The person agreed to lose work that is only in the session's folder. Without it, such work answers
    /// `confirmation_required`. Only for a server with the `sessionLifecycle` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discard_uncommitted: Option<bool>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteSessionAnswer {
    /// What could not be deleted from the disk, in words for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureSessionArgs {
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Empty: back to the agent's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Empty: back to the model's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Send this only when the row has `fast`: elsewhere `true` is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<bool>,
    /// The agent that the person saw when they chose another. When the session has a third one now, nothing changes.
    /// This field and the ones below are only for a server with the `sessionLifecycle` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_agent: Option<String>,
    /// Who pays for the new `agent`, such as `subscription` or `nexus`. Without it, the same as before. Without `agent`, and
    /// only for a server with the `ownKey` feature: who pays for this session from now on. `nexus` is the
    /// organization's own key, for a session on the person's plan, until the plan resets. `planCredits` is the credits
    /// that the person bought from the plan's maker, until then too. `nexusAgent` lets Nexus's own agent go on with a
    /// session that waits for its plan, on Nexus credits, until then (the `nexusGoesOn` feature). `subscription` is back to the plan alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// The plan account that pays from the next turn on. Empty: the agent's own sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Whether the agent may start sessions of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestration: Option<bool>,
    pub idempotency_key: String,
}

/// The answer that gives the session's row after the change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RowAnswer {
    pub row: SessionRow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RewindSessionArgs {
    pub session: String,
    /// The `user` event to go back to: its `seq`.
    pub to: Seq,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddSessionCardArgs {
    pub session: String,
    /// The event to add: a `voiceCall`, or the `receipt` of a purchase.
    pub card: EventBody,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadAttachmentArgs {
    /// The session the message goes to. Absent: for a session that does not exist yet (`createSession`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The app's name for this upload: the same on each chunk.
    pub upload: String,
    pub name: String,
    pub media_type: String,
    /// The chunk's bytes, in base64. At most 512 KiB before encoding.
    pub data: String,
    /// The last chunk.
    pub done: bool,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadAttachmentAnswer {
    /// The attachment's id for `sendSessionMessage` or `createSession`, after the last chunk.
    pub attachment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSessionArgs {
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// Send this, `settled` and `snoozedUntil` only when the row has `listing`: an older server ignores them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    /// `false` brings the session back, and the merge of a pull request does not settle it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<bool>,
    /// A time in the past, such as `1970-01-01T00:00:00Z`, wakes the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<Time>,
    /// Go on by itself when the plan's usage limit resets, or not. `true` needs a row whose `limited` has `resetsAt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_at_reset: Option<bool>,
    /// Empty: no name. Send this only when the row has `name`: an older server ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ListAppActionsAnswer {
    pub actions: Vec<AppAction>,
}

/// One action of the shared catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AppAction {
    pub id: String,
    pub title: String,
    /// A JSON Schema of its arguments.
    pub args: Value,
    pub tier: ActionTier,
    /// Display hints, such as a shortcut or a group.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub hints: Map<String, Value>,
}

open_enum! {
    /// `read` changes nothing. `reversible` can be undone. `confirm` needs the person to agree first.
    pub enum ActionTier {
        Read = "read",
        Reversible = "reversible",
        Confirm = "confirm",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunAppActionArgs {
    pub action: String,
    #[serde(default)]
    pub args: Map<String, Value>,
    /// The `nexus.confirmToken` of a `confirmation_required` error, once the person agrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunAppActionAnswer {
    /// The run's id, for `undoAppAction`. Absent when the action cannot be undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default)]
    pub result: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UndoAppActionArgs {
    pub run: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AnswerUiRequestArgs {
    /// The `uiRequest`'s `id`. Closed since: `prompt_not_open`.
    pub request: String,
    #[serde(default)]
    pub answer: Value,
    /// The app could not do the work. The agent reads this, so say in plain words what went wrong. `answer` then counts
    /// for nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
