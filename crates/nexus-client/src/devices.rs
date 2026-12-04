//! Gateway's device routes: the devices that hold a person's keys, their approval and revocation, the organization's
//! recovery key, and who the token belongs to.
//!
//! Not [`crate::device`], which is the device-code sign-in. Each path is named once here. The caller sends the call
//! with its own transport and reads the answer as it always did.

/// `GET`: the person's devices. `POST`: register this device.
pub const DEVICES: &str = "/v1/devices";
/// `GET`: who the signed-in token belongs to, and what they may do.
pub const WHOAMI: &str = "/v1/auth/whoami";
/// `GET`: the organization's recovery key, for an owner.
pub const RECOVERY_KEY: &str = "/v1/orgs/recovery-key";

/// `POST`: approve one device with another's signature. The id goes into the path as it is, as the page always sent it.
pub fn approve(id: &str) -> String {
    format!("{DEVICES}/{id}/approve")
}

/// `POST`: revoke one device. The id goes into the path as it is, as the page always sent it.
pub fn revoke(id: &str) -> String {
    format!("{DEVICES}/{id}/revoke")
}

/// `GET`: when each of the person's devices last said it is here: a phone's signed heartbeat while its app is open. An
/// older Gateway answers 404: read it, or any other failure, as no data.
pub const PRESENCE: &str = "/v1/devices/presence";
/// A device seen this recently reads as online: a phone says it is here every 25 s (kit's `ONLINE_MS`).
pub const ONLINE_MS: i64 = 60_000;

/// [`PRESENCE`]'s answer, as times on this computer's clock: each device's last heartbeat, read at `now_ms`. Gateway
/// gives its own times and its clock (`serverTime`), so the age of each is right whatever this clock says.
pub fn last_seen(value: &serde_json::Value, now_ms: i64) -> std::collections::HashMap<String, i64> {
    let Some(server_time) = value.get("serverTime").and_then(serde_json::Value::as_i64) else {
        return Default::default();
    };
    value
        .get("devices")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row.get("deviceId")?.as_str()?;
            let at = row.get("lastSeenAt")?.as_i64()?;
            Some((id.to_string(), now_ms - (server_time - at).max(0)))
        })
        .collect()
}

/// Whether a device last seen at `seen_ms` is online at `now_ms`, both this computer's clock ([`last_seen`]).
pub fn online(seen_ms: i64, now_ms: i64) -> bool {
    now_ms - seen_ms < ONLINE_MS
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
