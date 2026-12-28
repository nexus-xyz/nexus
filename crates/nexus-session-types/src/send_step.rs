//! What a message sent to a session waits on before the workbench logs it: the plain data of `wb:send_step`. The
//! workbench's `send_step` tells it, and the app shows the latest step on the session's now line.

use serde::{Deserialize, Serialize};

/// A step a message to session `thread_id` waits on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendStep {
    pub thread_id: String,
    pub step: Step,
}

/// What the message waits on, in the order `send_logged` meets them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Step {
    /// The session's first start or a revert is under way: the message goes after it.
    Starting,
    /// The session is near a plan limit: the plan readings are read again before it may move.
    PlanUsage,
    /// The session's agent is stopping: the message goes to a fresh one (`settle`).
    Stopping,
    /// What `count` subsessions changed is still being measured, so their results go with the message.
    Subsessions { count: usize },
}
