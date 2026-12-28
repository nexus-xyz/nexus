//! The hand-over of folders after an app took the place of an older one, under the `ownWorktrees` feature: a session that
//! works in a folder that the older app made becomes the owner of that folder. Only the person's own app calls it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnSessionWorktreesArgs {
    /// The whole path of the data folder of the app that made the folders. That app must not run, nor its background
    /// service.
    pub other_data: String,
    pub sessions: Vec<SessionToOwn>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionToOwn {
    pub session: String,
    /// The id that the same session has in the other app, when it is not the same one. A later delete of the session then
    /// also deletes the saved points under that id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnSessionWorktreesAnswer {
    /// The sessions whose worktree is their own now, also the ones where it was before.
    pub owned: Vec<String>,
    /// What stays the other app's. A session can be here for its saved points, and in `owned` for its folder.
    pub left: Vec<LeftToTheOther>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeftToTheOther {
    pub session: String,
    pub what: OtherAppsPart,
    /// Why, in words for a log.
    pub reason: String,
}

open_enum! {
    pub enum OtherAppsPart {
        /// The folder and its branch. The session still borrows them.
        Folder = "folder",
        /// The saved points under `was`. No delete of the session takes them.
        SavedPoints = "savedPoints",
    }
}
