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
    /// Only says what would happen to the files.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RewindSessionWithFilesAnswer {
    /// How many files changed, or would change.
    pub files: u32,
    /// The files that came since `after` and stay, because nothing shows that the agent made them as they are now. At
    /// most 200 paths.
    pub stayed: Vec<String>,
    /// How many files stay.
    pub stayed_count: u32,
    /// The files that changed after the agent's last turn, and lose that change because an older one comes back. Nothing
    /// shows who changed them. At most 200 paths.
    pub edited: Vec<String>,
    /// How many files lose such a change.
    pub edited_count: u32,
}
