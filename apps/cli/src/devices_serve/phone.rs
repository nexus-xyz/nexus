//! `nexus devices phone`: connect a phone to this computer, as the desktop's Settings › Devices › Connect phone does.
//! The workbench makes the same signed invitation (`Api::phone_invitation_begin`), shown here as a QR code. The phone
//! scans it with its Connect a computer screen and sends a sealed request. The person compares the phone's code and
//! approves it here (`Api::phone_invitation_approve`), and the phone hears a signed decision. The approval grants the
//! phone this computer (`code_control_device_grants` in the service's store) and turns Phone control on (`nexus devices
//! control`), as the desktop's approval turns Remote control on. Under approvals, `nexus devices serve`
//! takes requests and commands only from a granted phone. Under Gateway's trust every device the person signs in on
//! is trusted, so nothing needs connecting.

use std::time::Duration;

use nexus_client::e2e;
use nexus_workbench::computer::Invitation;
use nexus_workbench::session_sync::DeviceTrust;
use nexus_workbench::session_sync::control_loop::{device_grants, revoke_device_grant, set_cli_control};
use nexus_workbench::store::Store;
use serde_json::{Value, json};

use super::{Places, attach, connect, ready};
use crate::cli::Cmd;
use crate::error::{CliError, Result, usage};
use crate::json::{a, js_string, s};

/// How often the connection is checked while the phone scans.
const POLL: Duration = Duration::from_secs(2);

/// The link the QR code holds, as the desktop makes it: the phone app's address with the invitation in its fragment.
pub fn link(invitation: &Invitation, app: Option<&str>) -> std::result::Result<String, String> {
    let bytes = serde_json::to_vec(invitation).map_err(|error| error.to_string())?;
    let base = app.unwrap_or("xyz.nexus.app://connect");
    let address = base.split('#').next().unwrap_or(base);
    Ok(format!("{address}#invite={}", e2e::b64u(&bytes)))
}

/// `nexus devices phone [list|revoke <device-id>]`.
pub fn phone_command(args: &[String], cmd: &Cmd) -> Result<i32> {
    match args.get(1).map(String::as_str) {
        None | Some("connect") => connect_phone(cmd),
        Some("list" | "ls") => list(cmd),
        Some("revoke") => revoke(args.get(2).map(String::as_str), cmd),
        Some(other) => usage(
            format!("Unknown phone command: {other}."),
            Some("Run `nexus devices phone`, `nexus devices phone list` or `nexus devices phone revoke <device-id>`."),
        ),
    }
}

/// The trust this computer follows for the signed-in person.
fn trust(cmd: &Cmd, user: &str) -> DeviceTrust {
    crate::this_computer::read(&cmd.core, cmd.ctx, &cmd.config.url, user).followed
}

const GATEWAY_TRUST: &str =
    "Gateway trusts every device you sign in on, so your phone reaches this computer with no code.";

fn connect_phone(cmd: &Cmd) -> Result<i32> {
    let ctx = cmd.ctx;
    let style = cmd.style;
    let identity = crate::phone_control::identity(&cmd.core, &cmd.config.url)?;
    if trust(cmd, &identity.user) == DeviceTrust::Gateway {
        cmd.out(format!("{} {GATEWAY_TRUST}", style.info));
        return Ok(0);
    }
    if !ctx.interactive {
        return Err(CliError::hint(
            "Connecting a phone needs you at this terminal: you compare its code and approve it.",
            "Run `nexus devices phone` in a terminal.",
        )
        .into());
    }
    let (token, device) = ready(cmd)?;
    let places = Places::of(ctx);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| CliError::new(format!("Could not start: {error}")))?;
    let gateway = cmd.config.url.clone();
    runtime.block_on(async {
        let host = connect(&gateway, &token, device, &places, ctx)
            .await
            .map_err(CliError::new)?;
        let api = attach(host, &places).map_err(CliError::new)?;
        let invitation = api.phone_invitation_begin().await.map_err(CliError::new)?;
        let link = link(&invitation, ctx.var("NEXUS_PHONE_APP_URL").as_deref()).map_err(CliError::new)?;
        cmd.out(format!(
            "On your phone, open Settings › Connections › Computers › Connect a computer, and scan this code for \"{}\":",
            invitation.computer_name
        ));
        match crate::devices::qr_lines(&link).filter(|_| ctx.columns.is_none_or(|columns| columns >= 60)) {
            Some(lines) => cmd.lines(lines),
            None => cmd.out(style.dim("This terminal is too narrow for the code. Make it wider, or open the link below on the phone.")),
        }
        cmd.out(style.dim(&format!("Or open this link on the phone: {link}")));
        cmd.out(style.dim("Waiting for the phone (the code works for 5 minutes; Ctrl-C stops)…"));
        let id = invitation.invite_id.clone();
        let status = loop {
            tokio::time::sleep(POLL).await;
            let status = api.phone_invitation_poll(id.clone()).await.map_err(CliError::new)?;
            match status.state.as_str() {
                "approving" => break status,
                "waiting" => continue,
                "expired" => {
                    return Err(CliError::hint(
                        "The connection code expired before a phone scanned it.",
                        "Run `nexus devices phone` to show a new one.",
                    )
                    .into());
                }
                _ => return Err(CliError::new("The connection was cancelled.").into()),
            }
        };
        let (Some(phone), Some(code)) = (status.device_id.clone(), status.code.clone()) else {
            return Err(CliError::new("The phone's request could not be read. Run `nexus devices phone` again.").into());
        };
        let name = status.name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| phone.clone());
        cmd.out(format!(
            "{} asks to connect. Check that the phone shows this code: {}",
            style.bold(&name),
            style.bold(&crate::devices::grouped(&code))
        ));
        let question = "Approve phone? [y/N] ";
        if !ctx.io.write(question) {
            cmd.out(question);
        }
        let answer = ctx.io.read_line().unwrap_or_default().trim().to_lowercase();
        if answer != "y" && answer != "yes" {
            let _ = api.phone_invitation_cancel(id).await;
            cmd.out(style.dim("Nothing was approved."));
            return Ok(1);
        }
        let done = api
            .phone_invitation_approve(id, phone, code)
            .await
            .map_err(CliError::new)?;
        if done.state != "connected" {
            return Err(CliError::new("The phone was not connected. Run `nexus devices phone` again.").into());
        }
        // Approving the phone is consent to its control: Phone control turns on, as the desktop's approval turns
        // Remote control on. `nexus devices control off` turns it off again.
        let log = Store::open(&places.log).map_err(CliError::new)?;
        set_cli_control(&log, &identity, true).map_err(CliError::new)?;
        cmd.out(format!(
            "{} Connected {name}. Phone control is on: it can start sessions here while `nexus devices serve` runs.",
            style.ok
        ));
        Ok(0)
    })
}

/// The phones this computer granted, with their names and states from the person's devices.
fn grants(cmd: &Cmd) -> Result<(Vec<Value>, DeviceTrust)> {
    let identity = crate::phone_control::identity(&cmd.core, &cmd.config.url)?;
    let places = Places::of(cmd.ctx);
    let ids = if places.store().is_file() {
        let store = Store::open(&places.store()).map_err(CliError::new)?;
        device_grants(&store, &identity).map_err(CliError::new)?
    } else {
        Vec::new()
    };
    let listed = cmd.core.get("/v1/devices")?;
    let devices = a(&listed, "devices");
    let rows = ids
        .into_iter()
        .map(|id| {
            let device = devices.iter().find(|device| s(device, "id") == Some(id.as_str()));
            json!({
                "id": id,
                "name": device.map(|device| js_string(device.get("name"))),
                "state": device.map(crate::devices::status).unwrap_or_else(|| "unknown".into()),
            })
        })
        .collect();
    Ok((rows, trust(cmd, &identity.user)))
}

fn list(cmd: &Cmd) -> Result<i32> {
    let style = cmd.style;
    let (rows, trust) = grants(cmd)?;
    if cmd.json {
        return Ok(cmd.print(&json!({ "phones": rows, "trust": crate::this_computer::trust_name(trust) })));
    }
    if rows.is_empty() {
        cmd.out(format!(
            "{} No phone is connected to this computer. Run {} to connect one.",
            style.info,
            style.cyan("nexus devices phone")
        ));
    }
    for row in &rows {
        cmd.out(format!(
            "{}  {}  {}",
            js_string(row.get("name")),
            style.dim(&js_string(row.get("id"))),
            js_string(row.get("state"))
        ));
    }
    if trust == DeviceTrust::Gateway {
        cmd.out(style.dim(GATEWAY_TRUST));
    }
    Ok(0)
}

fn revoke(target: Option<&str>, cmd: &Cmd) -> Result<i32> {
    let Some(target) = target.filter(|id| !id.is_empty()) else {
        return usage(
            "Name the phone to disconnect: nexus devices phone revoke <device-id>.",
            Some("`nexus devices phone list` lists them."),
        );
    };
    let identity = crate::phone_control::identity(&cmd.core, &cmd.config.url)?;
    let places = Places::of(cmd.ctx);
    let removed = places.store().is_file()
        && revoke_device_grant(&Store::open(&places.store()).map_err(CliError::new)?, &identity, target)
            .map_err(CliError::new)?;
    if cmd.json {
        return Ok(cmd.print(&json!({ "device": target, "revoked": removed })));
    }
    if !removed {
        return Err(CliError::hint(
            format!("{target} is not connected to this computer."),
            "`nexus devices phone list` lists the phones that are.",
        )
        .into());
    }
    cmd.out(format!(
        "{} {target} can no longer start sessions or send commands here. It stays one of your devices: `nexus devices revoke` removes it everywhere.",
        cmd.style.ok
    ));
    Ok(0)
}
