//! Gateway's team routes: who is online (presence) and the organization's settings.
//!
//! Each path is named once here. The caller sends the call with its own transport. The answers of `/v1/presence` and
//! `/v1/presence/settings` have their shapes in `nexus-desktop-core`'s `presence`.

/// `GET`: who in the organization is online, and this person's own `showOnline`. `POST`: this person's heartbeat,
/// with what they are doing.
pub const PRESENCE: &str = "/v1/presence";
/// `GET` and `PUT`: whether this person shows as online to teammates (`showOnline`).
pub const PRESENCE_SETTINGS: &str = "/v1/presence/settings";
/// `GET`: the organization's settings.
pub const ORG_SETTINGS: &str = "/v1/orgs/settings";
