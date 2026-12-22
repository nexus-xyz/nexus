//! This computer as one of the person's devices, set up by signing in, as the desktop app's
//! `pages/devices/sign_in.rs` does it. When Gateway vouches for the person's devices (`GET /v1/devices` answers
//! `trust: "gateway"`), `nexus auth login` makes this computer's key and registers it. Under approvals it registers this
//! computer only when it is the person's first device (no trusted or revoked device): Gateway trusts that one at once.
//! Otherwise nothing is registered here and the keychain is not read.

use serde_json::Value;

use crate::Context;
use crate::client::Client;
use crate::error::Result;
use crate::json::{a, s};

/// Whether the sign-in is a person's: an API key's has no devices.
fn is_person(whoami: &Value) -> bool {
    s(whoami, "kind") == Some("person") && s(whoami, "userId").is_some_and(|user| !user.is_empty())
}

/// What a sign-in did with this computer's registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    /// The sign-in is not a person's (an API key): nothing changed.
    NotAPerson,
    /// Gateway wants approvals: nothing changed.
    Approvals,
    /// The organization keeps nothing on this computer (`AllowLocalCache`): nothing changed.
    Managed,
    /// Gateway lists this computer's key as revoked. The person revoked it, so nothing changed.
    Revoked,
    /// Gateway trusts this computer: it listed its key already, or the key registered now.
    Trusted,
    /// Under approvals, with no trusted or revoked device, this computer registered as the person's first device.
    FirstDevice,
    /// Under approvals this computer registered as the first device, and Gateway keeps it pending: another device
    /// became trusted first.
    Waiting,
}

impl Registration {
    /// Its name in `--json`.
    pub fn name(self) -> &'static str {
        match self {
            Registration::NotAPerson => "not_a_person",
            Registration::Approvals => "approvals",
            Registration::Managed => "managed",
            Registration::Revoked => "revoked",
            Registration::Trusted => "trusted",
            Registration::FirstDevice => "first_device",
            Registration::Waiting => "waiting",
        }
    }
}

/// Whether a directory under approvals lists no trusted or revoked device, so a new registration is the person's first
/// device. Pending rows do not count: nothing approved them.
fn is_first_device(directory: &Value) -> bool {
    a(directory, "devices")
        .iter()
        .all(|device| s(device, "state") == Some("pending"))
}

/// After a person signs in: in gateway mode, make this computer's key and register it when Gateway does not list it.
/// A key left pending from approvals registers again: Gateway trusts the same key now. A trusted key needs nothing,
/// and a revoked one stays revoked. Under approvals, register this computer when it would be the person's first device.
/// `local_cache` is the managed [`allow_local_cache`].
pub fn register(core: &Client, ctx: &Context, gateway: &str, name: &str, local_cache: bool) -> Result<Registration> {
    if !is_person(&core.get("/v1/auth/whoami")?) {
        return Ok(Registration::NotAPerson);
    }
    let directory = core.get("/v1/devices")?;
    // An absent or unknown `trust` reads as approvals.
    let vouched = s(&directory, "trust") == Some("gateway");
    if !vouched && !(local_cache && is_first_device(&directory)) {
        return Ok(Registration::Approvals);
    }
    if !local_cache {
        return Ok(Registration::Managed);
    }
    let (key, _) = crate::device_key::load_or_create(ctx, gateway)?;
    let status_in = |directory: &Value| {
        a(directory, "devices")
            .iter()
            .find(|device| crate::devices::is_mine(device, &key))
            .map(crate::devices::status)
    };
    let listed = status_in(&directory);
    if vouched {
        return match listed.as_deref() {
            Some("trusted") => Ok(Registration::Trusted),
            Some("revoked") => Ok(Registration::Revoked),
            _ => crate::devices::register_key(core, name, &key).map(|_| Registration::Trusted),
        };
    }
    if listed.as_deref() != Some("pending") {
        crate::devices::register_key(core, name, &key)?;
    }
    // Gateway decides: a computer it keeps pending waits for an approval.
    Ok(match status_in(&core.get("/v1/devices")?).as_deref() {
        Some("trusted") => Registration::FirstDevice,
        _ => Registration::Waiting,
    })
}

/// A switch's value as macOS preferences and the Windows registry print it. A value the CLI cannot read is off, the
/// restrictive reading.
fn set_switch(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "enabled" | "0x1"
    )
}

/// The managed `AllowLocalCache`, from where the desktop app reads it (`src-tauri/src/policy.rs`): macOS preferences
/// in `xyz.nexus.mac` (a configuration profile's forced value included), else Windows Group Policy, HKLM then HKCU.
/// Unset, it is on; set to a value the CLI cannot read, it is off. Linux has no managed preferences, as for the
/// desktop.
pub fn allow_local_cache() -> bool {
    let read = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
    };
    if cfg!(target_os = "macos") {
        return read("/usr/bin/defaults", &["read", "xyz.nexus.mac", "AllowLocalCache"])
            .as_deref()
            .is_none_or(set_switch);
    }
    if cfg!(windows) {
        for hive in [r"HKLM\Software\Policies\Nexus", r"HKCU\Software\Policies\Nexus"] {
            if let Some(text) = read("reg", &["query", hive, "/v", "AllowLocalCache"]) {
                return text.split_whitespace().last().is_some_and(set_switch);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_managed_switch_the_cli_cannot_read_is_off() {
        for on in ["1", "TRUE", "enabled", "on", "0x1"] {
            assert!(set_switch(on), "{on:?} is on");
        }
        for off in ["0\n", "0x0", " Off ", "maybe", ""] {
            assert!(!set_switch(off), "{off:?} is off");
        }
    }
}
