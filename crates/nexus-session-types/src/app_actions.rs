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
    /// The schedule a `schedule.enable` card turns on, whole: `nexus_workbench::schedules::approval::ScheduleCard`
    /// as JSON, read with `ScheduleCard::of`. This crate does not know the schedule types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Box<serde_json::Value>>,
}
