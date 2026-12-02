//! Gateway's team routes: who is online (presence), the team-visible coding sessions and the organization's settings
//! that turn them on.
//!
//! Each path is named once here. The caller sends the call with its own transport. Two kinds of answer live here:
//!
//! - [`OrgSettings`] reads leniently, as the desktop read the raw JSON: a missing field or one of the wrong type reads
//!   as absent ([`read`]).
//! - [`Threads`] and [`Followed`] read strictly, as the desktop's sidebar always did: an answer without `threads`, or a
//!   session without its ids, fails the whole read, so a broken answer never shows a half list.
//!
//! The answers of `/v1/presence` and `/v1/presence/settings` have their shapes in `nexus-desktop-core`'s `presence`,
//! and a full session's shape stays with the app, which reads its agent and status with its own types.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::lenient::lenient;
use crate::url::enc;

/// `GET`: who in the organization is online, and this person's own `showOnline`. `POST`: this person's heartbeat,
/// with what they are doing.
pub const PRESENCE: &str = "/v1/presence";
/// `GET` and `PUT`: whether this person shows as online to teammates (`showOnline`).
pub const PRESENCE_SETTINGS: &str = "/v1/presence/settings";
/// `GET`: the organization's settings ([`OrgSettings`]).
pub const ORG_SETTINGS: &str = "/v1/orgs/settings";
/// `GET`: the team-visible sessions this person follows ([`Threads`] of [`Followed`]), as Nexus UI's `followedThreads`
/// asks it.
pub const FOLLOWING: &str = "/v1/threads?scope=following&limit=20";

const THREADS: &str = "/v1/threads";

/// `GET`: the team's sessions, newest first, at most 50 ([`Threads`]). `person` keeps one teammate's.
pub fn team_threads(person: Option<&str>) -> String {
    let person = person
        .map(|person| format!("&person={}", enc(person)))
        .unwrap_or_default();
    format!("{THREADS}?scope=team&limit=50{person}")
}

/// `GET`: one session's header.
pub fn thread(id: &str) -> String {
    format!("{THREADS}/{}", enc(id))
}

/// `POST`: this viewer's heartbeat on one session (`client`, `seq`), or its leave (`client`, `leave: true`).
pub fn thread_presence(id: &str) -> String {
    format!("{THREADS}/{}/presence", enc(id))
}

/// `PUT` follows one session, `DELETE` unfollows it. Gateway answers with the session's header.
pub fn thread_follow(id: &str) -> String {
    format!("{THREADS}/{}/follow", enc(id))
}

/// `GET`, as server-sent events: one session's ciphertext-free notifications, from the start.
pub fn thread_stream(id: &str) -> String {
    format!("{THREADS}/{}/stream?after=-1", enc(id))
}

/// Read a lenient answer ([`OrgSettings`]) into its shape. An answer that is not an object reads as the empty shape.
pub fn read<T: DeserializeOwned + Default>(answer: &Value) -> T {
    crate::lenient::read(answer)
}

/// `GET /v1/orgs/settings`: only what the team routes need.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgSettings {
    /// Members watch each other's sessions. Only `true` turns it on.
    #[serde(default, deserialize_with = "lenient")]
    pub multiplayer_sessions: Option<bool>,
}

/// A `/v1/threads` list. Strict: an answer without a `threads` list does not read.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Threads<T> {
    pub threads: Vec<T>,
}

/// One followed session ([`FOLLOWING`]): only what the sidebar's row shows.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    pub thread_id: String,
    pub person_id: String,
    pub agent: Option<String>,
    pub status: Option<String>,
}

#[cfg(test)]
#[path = "team_tests.rs"]
mod tests;
