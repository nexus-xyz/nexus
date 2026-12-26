//! Sessions that come from another session: a fork, a side chat and a subsession, and how each one ends.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Seq;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartFromSessionArgs {
    /// The session that the new one comes from.
    pub session: String,
    pub start: RelatedStart,
    pub idempotency_key: String,
}

/// What the new session is to the one it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RelatedStart {
    /// It goes on from the end of a turn, in a folder of its own, with the files as they were then.
    Fork {
        /// The `turnEnd` event to go on from: its `seq`. Absent: the latest turn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Seq>,
        /// Go on with this agent, on the person's own plan. Absent: the same agent, and the same payer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        /// The plan account that pays. It needs `agent`. Absent: the agent's own sign-in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    /// A conversation beside the session, in its folder. It knows what was said so far, and it only reads.
    SideChat,
    /// A session under this one, with this task.
    Child { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FinishSessionArgs {
    pub session: String,
    pub how: SessionFinish,
    pub idempotency_key: String,
}

open_enum! {
    /// How a session that comes from another one ends.
    pub enum SessionFinish {
        /// A fork or a side chat: its last answer goes to the session it comes from, as a message.
        SendBack = "sendBack",
        /// A subsession: its branch goes into the branch of its parent. With the `mergeBack` feature also another session
        /// with its own branch: that goes into the branch it was made from, `base` in `getSessionGit`, in the project's
        /// folder on the session's computer. No remote is needed, and nothing is pushed.
        Merge = "merge",
        /// A subsession: the same, and the other tries at its task go to the archive.
        Keep = "keep",
        /// A subsession: its agent stops, and it goes to the archive.
        Discard = "discard",
        /// A side chat: it is deleted when nobody wrote in it, else it stays.
        Close = "close",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FinishSessionAnswer {
    /// What the merge did. After `merge` and `keep`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<SessionMerge>,
    /// The sessions that went to the archive.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discarded: Vec<String>,
    /// The session is gone. After `close`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionMerge {
    pub kind: SessionMergeKind,
    /// The session's branch.
    pub branch: String,
    /// The branch that has its work now: of its parent, or the one the session's branch was made from.
    pub into: String,
    /// The merge commit. After `merged`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The files that conflict. After `conflict`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

open_enum! {
    pub enum SessionMergeKind {
        Merged = "merged",
        /// `into` has every commit already.
        UpToDate = "upToDate",
        /// Nothing changed: both folders and both branches are as they were.
        Conflict = "conflict",
    }
}
