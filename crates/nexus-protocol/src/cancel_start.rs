//! Ending a cloud session's start before its agent has the first message, under the `cancelStart` feature.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CancelSessionStartArgs {
    /// As in the row that `createSession` answered.
    pub session: String,
    pub idempotency_key: String,
}
