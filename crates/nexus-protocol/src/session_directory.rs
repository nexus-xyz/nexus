//! The person's sessions elsewhere (the `sessionDirectory` feature): on their other computers, on cloud machines and
//! in bot runs, as Gateway's session directory lists them. An app shows them, for example to mention one in a message.
//!
//! The engine answers the directory as it last read it, with only what the directory holds: no message and no
//! transcript. A session of the engine's own computer, and a session that ended, are left out.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionDirectory {
    /// The sessions, as the directory orders them. Empty with `unavailable`.
    pub sessions: Vec<DirectorySession>,
    /// Why the engine has no directory to read. Absent when it has one, even an empty one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<DirectoryUnavailable>,
}

open_enum! {
    /// Why an engine has no session directory.
    pub enum DirectoryUnavailable {
        /// The engine is not signed in to Gateway.
        SignedOut = "signedOut",
        /// The person's account does not have the session mesh.
        MeshOff = "meshOff",
    }
}

/// One session elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DirectorySession {
    /// The session's id. An agent messages the session by this id.
    pub id: String,
    pub kind: DirectorySessionKind,
    pub title: String,
    /// The session's status, as its own server says it, such as `idle` or `running`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The name of the session's project on its own computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    /// The id of the computer the session runs on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer_id: Option<String>,
    /// Its computer is online now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub online: bool,
    pub reach: DirectoryReach,
}

open_enum! {
    /// Where a session elsewhere runs.
    pub enum DirectorySessionKind {
        /// On another of the person's computers.
        Local = "local",
        /// On a cloud machine.
        Cloud = "cloud",
        /// In a bot's run.
        BotRun = "botRun",
    }
}

open_enum! {
    /// How a message reaches a session elsewhere.
    pub enum DirectoryReach {
        /// At once.
        Direct = "direct",
        /// Gateway holds it until the session's computer is online.
        Held = "held",
    }
}
