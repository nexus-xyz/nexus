//! `nexus devices`: the person's devices, and revoking one. Signing in registers this computer (`this_computer.rs`). A
//! revocation is signed with this computer's key (`device_key.rs`). Session sync, phone control and Remote control were
//! removed: their commands say so in one line and succeed ([`REMOVED_COMMANDS`]).

use std::collections::HashMap;

use nexus_client::e2e::{self, DeviceKey};
use serde_json::{Value, json};

use crate::cli::Cmd;
use crate::client::enc;
use crate::error::{CliError, Result, usage};
use crate::json::{a, js_string, s};
use crate::style::{Style, ago, col, list, pad_end, rows_of};

pub const DEVICES_COMMANDS: &[(&str, &str)] = &[
    (
        "list [--json]",
        "Your devices, oldest first: this computer, each one's state, and when each phone was last seen in the Nexus app",
    ),
    (
        "revoke <device-id> [--yes]",
        "Revoke a device with this computer's key. Revoking this computer also deletes its key",
    ),
];

/// The removed `nexus devices` commands. Each says it was removed and exits 0, so a script or a login item that still
/// runs one goes on and does not restart in a loop. Help lists none.
/// Only `serve --uninstall` still works.
const REMOVED_COMMANDS: &[&str] = &[
    "pair", "org-key", "reset", "recover", "control", "trust", "serve", "phone", "folders",
];
/// What a removed command says.
pub const REMOVED: &str =
    "Session sync, phone control and Remote control were removed. Local sessions stay on this computer.";
/// How long a pending device can be approved: Gateway's `PAIRING_TTL_MS`.
const PENDING_SECS: i64 = 15 * 60;

pub fn devices_help(style: &Style) -> Vec<String> {
    let mut lines = vec![
        format!("{}  nexus devices <command> [options]", style.bold("Usage")),
        String::new(),
    ];
    lines.extend(
        DEVICES_COMMANDS
            .iter()
            .map(|(name, text)| format!("  {}{text}", style.cyan(&pad_end(name, 46)))),
    );
    lines
}

/// The code people compare: the fingerprint's first 10 bytes in base32 (ADR I3), as four groups of four.
pub fn grouped(code: &str) -> String {
    code.as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn key32(text: &str) -> Option<[u8; 32]> {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text)
        .ok()?
        .try_into()
        .ok()
}

/// A listed device's code, from the keys Gateway lists.
fn code_of(device: &Value) -> Option<String> {
    let encryption = key32(s(device, "encryptionKey")?)?;
    let signing = key32(s(device, "signingKey")?)?;
    Some(e2e::short_code(&e2e::fingerprint(&encryption, Some(&signing))))
}

/// Whether Gateway lists `device` with this key's public halves.
pub(crate) fn is_mine(device: &Value, key: &DeviceKey) -> bool {
    s(device, "encryptionKey") == Some(e2e::b64u(&key.encryption_key()).as_str())
        && s(device, "signingKey") == Some(e2e::b64u(&key.signing_key()).as_str())
}

/// `trusted`, `pending`, `expired` (pending past 15 minutes) or `revoked`, as `kit/src/pairing.ts` says.
pub(crate) fn status(device: &Value) -> String {
    let state = js_string(device.get("state"));
    if state != "pending" {
        return state;
    }
    let created = s(device, "createdAt")
        .and_then(|at| time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339).ok());
    let waited = created.map(|at| time::OffsetDateTime::now_utc() - at);
    match waited {
        Some(waited) if waited.whole_seconds() > PENDING_SECS => "expired".into(),
        _ => state,
    }
}

/// Whether `nexus devices {action}` was removed ([`REMOVED_COMMANDS`]).
pub(crate) fn removed(action: &str) -> bool {
    REMOVED_COMMANDS.contains(&action)
}

pub fn devices_command(args: &[String], cmd: &Cmd) -> Result<i32> {
    let action = args.first().map(String::as_str).unwrap_or("list");
    match action {
        "help" => {
            if cmd.json {
                return Ok(cmd.print(&json!({
                    "usage": "nexus devices <command>",
                    "commands": ["list", "revoke"],
                })));
            }
            cmd.lines(devices_help(cmd.style));
            Ok(0)
        }
        "list" | "ls" => list_devices(cmd),
        "revoke" => revoke(args.get(1).map(String::as_str), cmd),
        // A login item an earlier version installed outlives its command: this still stops and removes it.
        "serve" if cmd.has("uninstall") || cmd.flag("uninstall").is_some() => {
            crate::devices_login_item::uninstall_command(cmd)
        }
        action if removed(action) => {
            if cmd.json {
                return Ok(cmd.print(&json!({ "removed": true, "message": REMOVED })));
            }
            cmd.out(REMOVED);
            Ok(0)
        }
        other => usage(
            format!("Unknown devices command: {other}."),
            Some("Run `nexus devices help`."),
        ),
    }
}

fn devices(cmd: &Cmd) -> Result<Vec<Value>> {
    let answer = cmd.core.get("/v1/devices")?;
    Ok(a(&answer, "devices").to_vec())
}

/// When each device last said it is here, on this computer's clock. An older Gateway (404) or a failed read
/// gives none: the list shows no time.
pub(crate) fn last_seen(cmd: &Cmd, now: i64) -> HashMap<String, i64> {
    cmd.core
        .get(nexus_client::devices::PRESENCE)
        .map(|answer| nexus_client::devices::last_seen(&answer, now))
        .unwrap_or_default()
}

/// The "Last seen" cell: `online` within the last minute, else how long ago; "-" for a
/// device that never said it is here.
pub(crate) fn seen_text(seen: Option<i64>, now: i64) -> String {
    match seen {
        None => "-".into(),
        Some(seen) if nexus_client::devices::online(seen, now) => "online".into(),
        Some(seen) => nexus_workbench::elapsed::ago(seen, now),
    }
}

fn list_devices(cmd: &Cmd) -> Result<i32> {
    let style = cmd.style;
    let key = crate::device_key::stored(cmd.ctx, &cmd.config.url)?;
    let listed = devices(cmd)?;
    let now = nexus_workbench::now_ms();
    let seen = last_seen(cmd, now);
    let mine = key
        .as_ref()
        .and_then(|key| listed.iter().find(|device| is_mine(device, key)))
        .and_then(|device| s(device, "id"))
        .map(String::from);
    if cmd.json {
        let devices: Vec<Value> = listed
            .iter()
            .map(|device| {
                let mut device = device.clone();
                device["status"] = json!(status(&device));
                device["code"] = json!(code_of(&device));
                let at = s(&device, "id").and_then(|id| seen.get(id)).copied();
                device["lastSeenAt"] = json!(at);
                device["online"] = json!(at.is_some_and(|at| nexus_client::devices::online(at, now)));
                device
            })
            .collect();
        return Ok(cmd.print(&json!({ "devices": devices, "thisDevice": mine })));
    }
    if listed.is_empty() {
        cmd.out(format!(
            "{} No devices yet. Run {} to add this computer.",
            style.info,
            style.cyan("nexus auth login")
        ));
        return Ok(0);
    }
    let rows: Vec<Vec<String>> = listed
        .iter()
        .map(|device| {
            let id = js_string(device.get("id"));
            let name = if mine.as_deref() == Some(id.as_str()) {
                format!("{} {}", js_string(device.get("name")), style.dim("(this computer)"))
            } else {
                js_string(device.get("name"))
            };
            let last = seen_text(seen.get(&id).copied(), now);
            vec![
                name,
                id,
                status(device),
                code_of(device).map(|code| grouped(&code)).unwrap_or_default(),
                ago(s(device, "createdAt").unwrap_or("")),
                last,
            ]
        })
        .collect();
    cmd.lines(list(
        style,
        &[
            col("Device"),
            col("Id"),
            col("State"),
            col("Code"),
            col("Added"),
            col("Last seen"),
        ],
        rows_of(rows),
        None,
    ));
    Ok(0)
}

/// This computer's default name in the person's devices.
pub(crate) fn device_name(ctx: &crate::Context) -> String {
    match &ctx.hostname {
        Some(host) => format!("nexus CLI on {host}"),
        None => "nexus CLI".to_string(),
    }
}

/// Registers `key` as one of the person's devices. Under Gateway's trust it is trusted at once; under approvals it
/// waits for one.
pub(crate) fn register_key(core: &crate::client::Client, name: &str, key: &DeviceKey) -> Result<Value> {
    core.post(
        "/v1/devices",
        json!({
            "name": name,
            "encryptionKey": e2e::b64u(&key.encryption_key()),
            "signingKey": e2e::b64u(&key.signing_key()),
        }),
    )
}

fn revoke(target: Option<&str>, cmd: &Cmd) -> Result<i32> {
    let style = cmd.style;
    let Some(target) = target.filter(|id| !id.is_empty()) else {
        return usage(
            "Name the device to revoke: nexus devices revoke <device-id>.",
            Some("`nexus devices` lists them."),
        );
    };
    let gateway = cmd.config.url.clone();
    let Some(key) = crate::device_key::stored(cmd.ctx, &gateway)? else {
        return Err(CliError::hint(
            "This computer has no device key, so it cannot sign a revocation.",
            "Revoke it in Settings › Devices, or run `nexus auth login` to add this computer first.",
        )
        .into());
    };
    let listed = devices(cmd)?;
    let Some(me) = listed.iter().find(|device| is_mine(device, &key)) else {
        return Err(CliError::hint(
            "This computer is not one of your devices on this Gateway.",
            "Run `nexus auth login` first.",
        )
        .into());
    };
    let Some(device) = listed.iter().find(|device| s(device, "id") == Some(target)) else {
        return Err(CliError::hint(
            format!("You have no device {}.", style.bold(target)),
            "`nexus devices` lists them.",
        )
        .into());
    };
    let me_id = js_string(me.get("id"));
    let itself = me_id == target;
    if !itself && status(me) != "trusted" {
        return Err(CliError::hint(
            "Only a trusted device can revoke another, and this computer is not trusted yet.",
            "Revoke it from a trusted device (Settings › Devices).",
        )
        .into());
    }
    if status(device) == "revoked" {
        cmd.out(format!("{} {target} is already revoked.", style.info));
        return Ok(0);
    }
    if !cmd.has("yes") {
        let name = js_string(device.get("name"));
        if !cmd.ctx.interactive || cmd.json {
            return usage(
                format!("Revoking {name} is final: it gets no key for anything new."),
                Some(&format!("Run `nexus devices revoke {target} --yes` to go ahead.")),
            );
        }
        let question = format!("Revoke {name} ({target})? It is final. [y/N] ");
        if !cmd.ctx.io.write(&question) {
            cmd.out(&question);
        }
        let answer = cmd.ctx.io.read_line().unwrap_or_default().trim().to_lowercase();
        if answer != "y" && answer != "yes" {
            cmd.out(style.dim("Nothing changed."));
            return Ok(1);
        }
    }
    let message = e2e::revocation_message(target).map_err(|error| CliError::new(error.to_string()))?;
    let revoked = cmd.core.post(
        &format!("/v1/devices/{}/revoke", enc(target)),
        json!({ "revokerDeviceId": me_id, "signature": e2e::b64u(&key.sign(&message)) }),
    )?;
    if itself {
        crate::device_key::forget(cmd.ctx, &gateway)?;
    }
    if cmd.json {
        return Ok(cmd.print(&json!({ "device": revoked, "forgotKey": itself })));
    }
    cmd.out(format!(
        "{} Revoked {}{}",
        style.ok,
        js_string(device.get("name")),
        if itself {
            ", and deleted this computer's key."
        } else {
            "."
        }
    ));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_seen_reads_online_within_a_minute_else_how_long_ago() {
        let now = 100_000_000;
        assert_eq!(seen_text(Some(now - 30_000), now), "online");
        assert_eq!(seen_text(Some(now - 5 * 60_000), now), "5 min ago");
        assert_eq!(seen_text(Some(now - 3 * 3_600_000), now), "3 h ago");
        assert_eq!(seen_text(Some(now - 2 * 86_400_000), now), "2 days ago");
        assert_eq!(seen_text(None, now), "-", "a device that never said it is here");
    }

    #[test]
    fn the_code_comes_from_the_keys_gateway_lists() {
        let key = DeviceKey::generate();
        let code = e2e::short_code(&key.fingerprint());
        assert_eq!(code.len(), 16);
        assert_eq!(grouped(&code).len(), 19);
        let listed = json!({
            "encryptionKey": e2e::b64u(&key.encryption_key()),
            "signingKey": e2e::b64u(&key.signing_key()),
        });
        assert_eq!(code_of(&listed).as_deref(), Some(code.as_str()));
        assert!(is_mine(&listed, &key));
        assert!(!is_mine(&listed, &DeviceKey::generate()));
    }

    #[test]
    fn a_pending_device_expires_after_fifteen_minutes() {
        let at = |minutes: i64| {
            (time::OffsetDateTime::now_utc() - time::Duration::minutes(minutes))
                .format(&time::format_description::well_known::Rfc3339)
                .expect("time")
        };
        assert_eq!(status(&json!({ "state": "pending", "createdAt": at(1) })), "pending");
        assert_eq!(status(&json!({ "state": "pending", "createdAt": at(16) })), "expired");
        assert_eq!(status(&json!({ "state": "trusted", "createdAt": at(60) })), "trusted");
        assert_eq!(status(&json!({ "state": "revoked" })), "revoked");
    }
}
