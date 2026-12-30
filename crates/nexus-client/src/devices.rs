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

/// `GET`: the device reset an admin started for the person, if one is open.
pub const RESET: &str = "/v1/devices/reset";
/// `POST`: cancel the open reset, signed by a trusted device ([`crate::e2e::reset_cancel_message`]).
pub const RESET_CANCEL: &str = "/v1/devices/reset/cancel";
/// `POST`: claim a ready reset with the admin's code, and register this device as the person's new first device.
pub const RESET_CLAIM: &str = "/v1/devices/reset/claim";

/// `POST` starts, `GET` reads and `DELETE` cancels a member's device reset: an owner's or an admin's route.
pub fn member_reset(user_id: &str) -> String {
    format!("/v1/orgs/members/{user_id}/device-reset")
}

/// A device reset an owner or an admin started for a person who lost every device ([`RESET`],
/// [`member_reset`]). The person claims it on a new device with the admin's code once `ready_at` has passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reset {
    pub id: String,
    pub person_id: String,
    pub started_by: String,
    /// `waiting`, then `claimed`, `canceled` or `expired`.
    pub state: String,
    pub created_at: i64,
    pub ready_at: i64,
    pub expires_at: i64,
    /// Only in the answer that starts it: the one-time code the admin gives the person.
    pub claim_code: Option<String>,
}

impl Reset {
    /// Whether the person can still claim or cancel it.
    pub fn is_open(&self) -> bool {
        self.state == "waiting"
    }

    /// Whether its hold has passed at `now_ms`, so a claim can go through.
    pub fn is_ready(&self, now_ms: i64) -> bool {
        self.is_open() && now_ms >= self.ready_at
    }
}

/// A reset object, as Gateway answers it.
pub fn reset(value: &serde_json::Value) -> Option<Reset> {
    let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str).map(String::from);
    let time = |key: &str| value.get(key).and_then(serde_json::Value::as_i64);
    Some(Reset {
        id: text("id").filter(|id| !id.is_empty())?,
        person_id: text("personId").unwrap_or_default(),
        started_by: text("startedBy").unwrap_or_default(),
        state: text("state")?,
        created_at: time("createdAt").unwrap_or(0),
        ready_at: time("readyAt")?,
        expires_at: time("expiresAt").unwrap_or(0),
        claim_code: text("claimCode").filter(|code| !code.is_empty()),
    })
}

/// `{"reset": Reset | null}`, the answer of [`RESET`] and of [`member_reset`]'s `GET`: the open reset, if any.
pub fn open_reset(value: &serde_json::Value) -> Option<Reset> {
    value.get("reset").and_then(reset).filter(Reset::is_open)
}

/// Gateway's refusal codes for resets and the approvals setting, in a person's words. None for any other
/// code: the caller shows Gateway's own message.
pub fn refusal_text(code: &str) -> Option<&'static str> {
    Some(match code {
        "device_reset_not_ready" => "The reset is not ready yet. Try again after the time it shows.",
        "invalid_claim_code" => "That code is not right. Check it with your admin. Five wrong codes cancel the reset.",
        "device_reset_not_found" => "No reset is open for you. Ask an owner or an admin to start one.",
        "device_reset_self" => "You cannot reset your own devices. Ask another owner or admin.",
        "device_reset_open" => "A reset for this member is already open. Cancel it to start a new one.",
        "device_resets_unavailable" => "Device resets are not available on this Gateway yet.",
        "member_not_found" => "That person is not a member of your organization.",
        "invalid_signature" => "Gateway did not accept this device's signature.",
        "device_approvals_invalid" => "Gateway did not accept that value for Require approvals for new devices.",
        _ => return None,
    })
}

/// A failed call in a person's words: [`refusal_text`] for its code, else Gateway's message.
pub fn refusal(error: &crate::error::Error) -> String {
    match error {
        crate::error::Error::Core(core) => core
            .code
            .as_deref()
            .and_then(refusal_text)
            .map(String::from)
            .unwrap_or_else(|| error.to_string()),
        crate::error::Error::Transport(_) => error.to_string(),
    }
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
