//! The card a session shows when its agent asks to run an app action that needs the person's yes
//! (`nexus_workbench::app_actions::confirm`).

use serde::{Deserialize, Serialize};

/// What the card in the calling session asks (`actionRequests` on its summary).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionRequest {
    pub id: String,
    /// The action's id, such as `session.delete`.
    pub action: String,
    /// "Delete “Fix the build”?"
    pub question: String,
    /// One line on what it does.
    pub detail: String,
}
