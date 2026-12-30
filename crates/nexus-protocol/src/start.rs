//! Starting a session. The app sends an intent. The server fills in the rest by the person's, the project's and the
//! organization's rules, says where each value came from, and lists what the caller may pick instead.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::cloud_notes::CloudNotes;
use crate::open_enum;
use crate::rows::{Place, SessionRow};

/// What the caller asks for. Leave a field out to get the default. A value that `choices` does not allow gets
/// `start_refused`, with `param` naming the field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartIntent {
    /// Absent: a session with no project, only on a server with the `noProject` feature. It has no worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The first message. It may be empty in `resolveSessionStart`, while the person still types.
    pub text: String,
    /// Where to run it.
    #[serde(rename = "where", default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The engine also takes `default`: the agent's own model, over the one that the project or the person saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The engine also takes `default`: the model's own effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// What the agent may do on its own, such as `plan`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The account or service that runs the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The plan account that pays: an `id` from the agent's `accounts`, or as Gateway names it. It needs `agent`. Empty:
    /// the agent's own sign-in. The session stays on it: the server refuses the start, or lets a turn fail, before it
    /// takes another account or payer. What new sessions start on does not change. Only for a server with the
    /// `planAccount` feature: another one ignores it.
    #[serde(rename = "planAccount", default, skip_serializing_if = "Option::is_none")]
    pub plan_account: Option<String>,
    /// Work in a new git worktree, not in the project's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<bool>,
    /// The branch the worktree starts from. Only with a worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The name of the worktree's new branch. Only with a worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// How the branch's name starts when `branch` does not name it, such as `ada/`. An engine that keeps the person's
    /// own needs none.
    #[serde(rename = "branchPrefix", default, skip_serializing_if = "Option::is_none")]
    pub branch_prefix: Option<String>,
    /// The pull request to review: its URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// Attachments from `uploadAttachment`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// Keep nothing of the session after it closes. It does not sync, reads and writes no shared memory, exports no
    /// usage, and its agent keeps no history of its own. The server deletes it when it closes, and at its next start.
    /// It cannot go on after its agent ends. Only for a server with the `incognito` feature: another one ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incognito: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ResolveSessionStartAnswer {
    pub start: SessionStart,
    pub choices: StartChoices,
    /// The signed-in account this start is for, as the server names it. Send it back in `createSession`. A server whose
    /// connections each have one account leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// The start the server would use, or used. It leaves out `project`, `text` and `attachments`: they are always the
/// caller's own. To start exactly what a preview showed, send its values as the intent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionStart {
    #[serde(rename = "where")]
    pub place: StartPlace,
    pub agent: StartText,
    /// `null`: the agent's default model.
    pub model: StartText,
    /// `null`: the model's default.
    pub effort: StartText,
    pub mode: StartText,
    /// `null`: the agent's own sign-in.
    pub provider: StartText,
    /// The plan account that pays, as in the intent. In a preview without one: where new sessions start now. `null`: no
    /// plan pays, or the server picks the account only as the agent starts. Absent: no `planAccount` feature.
    #[serde(rename = "planAccount", default, skip_serializing_if = "Option::is_none")]
    pub plan_account: Option<StartText>,
    pub worktree: StartFlag,
    /// `null`: no worktree.
    pub base: StartText,
    /// `null`: no worktree, or a name made from the first message.
    pub branch: StartText,
    /// `null`: not a review.
    pub review: StartText,
}

/// A field of the start that holds text, and where its value came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartText {
    pub value: Option<String>,
    pub from: StartSource,
}

/// A field of the start that is on or off, and where its value came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartFlag {
    pub value: bool,
    pub from: StartSource,
}

/// Where the session runs, and where that value came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartPlace {
    pub value: Place,
    pub from: StartSource,
}

open_enum! {
    /// Where a value of the start came from.
    pub enum StartSource {
        /// The caller asked for it.
        Asked = "asked",
        /// The project's settings.
        Project = "project",
        /// The person's settings, or what they used last.
        Person = "person",
        /// The organization's rules, or the limits on this caller, decided it: they do not allow what a setting names.
        Policy = "policy",
        /// No setting names a value.
        Default = "default",
    }
}

/// The values this caller may pick for each field, for the start beside it: `model` lists the models of its agent.
/// An empty list: leave the field out. `branch` and `review` take any text, so they have no list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartChoices {
    #[serde(rename = "where")]
    pub place: Vec<PlaceChoice>,
    pub agent: Vec<Choice>,
    pub model: Vec<Choice>,
    pub effort: Vec<Choice>,
    pub mode: Vec<Choice>,
    pub provider: Vec<Choice>,
    pub worktree: Vec<bool>,
    /// The branches a worktree can start from, the usual one first.
    pub base: Vec<Choice>,
    /// The repository has more branches than `base` lists. The caller may name those too.
    #[serde(default)]
    pub more_bases: bool,
}

/// A value to pick, and its name for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Choice {
    pub value: String,
    pub name: String,
}

/// A place to pick, and its name for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlaceChoice {
    pub value: Place,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionArgs {
    /// The same intent as `resolveSessionStart` takes.
    #[serde(flatten)]
    pub intent: StartIntent,
    /// The `account` of the start that the person saw. When another account is signed in now, the server starts
    /// nothing and answers `start_refused`, with `account` as its `param`. Absent: any account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What `readNotesForCloud` of the person's own engine answered, for a cloud session. Only for a server with the
    /// `startNotes` feature: another one ignores it. Notes over the limits get `invalid_request`, with `notes` as its
    /// `param`, and nothing starts. They are no part of what makes a key the same start: other notes with the key of a
    /// session that started get that session, which keeps its first notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<CloudNotes>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CreateSessionAnswer {
    pub row: SessionRow,
    /// The start the server used.
    pub start: SessionStart,
    /// The first message's turn, for `getTurn`.
    pub turn: String,
}
