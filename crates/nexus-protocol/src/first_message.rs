//! The first message of a session that has no event yet, such as one whose machine still starts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

/// The message that a session starts with, until the session has its first event. Whoever may read the session may read
/// it. Its files come by name only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FirstMessage {
    /// The id its turn has, or will have.
    pub turn: String,
    pub text: String,
    /// The files that go with it, in the person's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FirstMessageFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FirstMessageFile {
    pub name: String,
    pub kind: FirstMessageFileKind,
}

open_enum! {
    /// Read an unknown kind as `file`.
    pub enum FirstMessageFileKind {
        Image = "image",
        File = "file",
    }
}
