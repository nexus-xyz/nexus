//! An app action an agent ran, as its `Notice` row records it ([`super::NoticeKind::AppAction`]). The row's text is the
//! line the agent reads, with the ids it needs. The person's row is drawn from this record instead: what the action
//! did, the titles of what it touched, and its undo.

use serde::{Deserialize, Serialize};

/// What an app action did ([`super::NoticeKind::AppAction`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppActionNotice {
    /// The action's id, such as `session.archive`.
    pub action: String,
    /// What it did, as the person reads it after a name: "archived 2 sessions".
    pub done: String,
    /// What it touched, in the order the action gave. Empty for an action that names nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<AppActionTarget>,
    /// The token the person's Undo sends (`wb_app_action_undo`). None: the change has no undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
    /// The token of the earlier change this one undid: that change's row reads as undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
    /// When it ran, in milliseconds since the epoch. Its undo lasts `nexus_workbench::app_actions::KEEP` from then.
    pub at_ms: i64,
}

/// One thing an app action touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppActionTarget {
    pub id: String,
    /// Its title when the action ran. Empty when it had none, or when Nexus does not keep titles for its kind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}
