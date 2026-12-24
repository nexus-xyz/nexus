//! Going back to an earlier message together with the files, under the `rewindFiles` feature.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::wire::Seq;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RewindSessionWithFilesArgs {
    pub session: String,
    /// The `user` event to go back to: its `seq`, as in `rewindSession`.
    pub to: Seq,
    /// The `turnEnd` event whose files come back: its `seq`, as in `restoreSessionFiles`. It must be the last turn that
    /// ended before `to`.
    pub after: Seq,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RewindSessionWithFilesAnswer {
    /// How many files changed.
    pub files: u32,
}
