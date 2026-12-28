//! Deleting a file of a session's folder, under the `deleteFile` feature: how a person discards a new one.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSessionFileArgs {
    pub session: String,
    /// The file itself: never a folder or a link.
    pub path: String,
    /// The hash of the file that the person looked at, as `readSessionFile` gives it.
    pub base_sha256: String,
    pub idempotency_key: String,
}
