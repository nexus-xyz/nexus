//! What a session's agent asks the person for beside its prompts: to start another session, or to change the app.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerSessionRequestArgs {
    pub session: String,
    /// The request's `id`. Answered or closed since: `prompt_not_open`.
    pub request: String,
    pub answer: SessionRequestAnswer,
    pub idempotency_key: String,
}

/// The person's answer. The first three answer a request to start a session, the last two a request to run an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SessionRequestAnswer {
    /// Start it in a session of its own.
    New {
        /// Where: `computer` or `cloud`. Absent: the place that the request names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<StartPlace>,
        /// Do the same for each later request in this project.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember: bool,
        /// With `remember`: where those start.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        later: Option<StartPlace>,
    },
    /// The agent does it itself, in its own session.
    Here {
        /// Do the same for each later request in this project.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember: bool,
    },
    /// Neither. The agent hears that the person closed the request.
    Dismiss,
    /// Run the action.
    Approve,
    /// Do not run it.
    Decline,
}

open_enum! {
    /// Where a session starts that an agent asked for.
    pub enum StartPlace {
        /// On this computer.
        Computer = "computer",
        Cloud = "cloud",
        /// Where the agent asks each time.
        Agent = "agent",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UndoSessionActionArgs {
    /// The session whose agent ran the action.
    pub session: String,
    /// The run's id.
    pub run: String,
    pub idempotency_key: String,
}
