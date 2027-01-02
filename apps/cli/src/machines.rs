//! `nexus machines`: your cloud machines in this organization, through `/v1/cloud/machines`. Read them, put one to
//! sleep, wake one, copy a sleeping one into a new session ([`crate::machines_clone`]), and delete them by id or in
//! bulk ([`crate::machines_delete`]). A machine belongs to one desktop session; creating one stays with the session in
//! the app. `--json` prints Gateway's answer as it is.
//!
//! Gateway may say what became of each machine's session (`sessionState`: `live`, `archived`, `deleted` or `none`),
//! when it was archived (`sessionArchivedAt`) and until when a sleeping machine's disk is kept (`restorableUntil`). An
//! older Gateway leaves them out: the list and `show` then skip them, and a pick by session state refuses.
//!
//! The noun is `machines`, not `cloud`: `nexus cloud` is the Nexus Cloud product's slug in the CLI grammar.

use reqwest::Method;
use serde_json::Value;

use crate::billing::when;
use crate::cli::Cmd;
use crate::client::enc;
use crate::error::{CliError, Error, Result, usage};
use crate::json::{a, js_string, s, t};
use crate::machines_clone::clone_command;
use crate::machines_delete::{Pick, delete_command, pick};
use crate::style::{Column, Row, ago, col, flex, kv, list, now_ms, pairs, parse_ms};

pub const MACHINE_COMMANDS: &[(&str, &str)] = &[
    (
        "list [--state <state>] [--archived] [--orphans]",
        "Your cloud machines, one per cloud session, newest first (also plain nexus machines); --archived: those of archived sessions, --orphans: those whose session is deleted or gone",
    ),
    (
        "show <id>",
        "One machine: its session, state, size, why it sleeps and until when its disk is kept",
    ),
    (
        "sleep <id>",
        "Put a machine to sleep: its disk is kept and its running time stops; the app wakes it when you use the session",
    ),
    (
        "wake <id>",
        "Wake a sleeping machine: it starts again from its kept disk",
    ),
    (
        "clone <id> [--title <text>] [--wait]",
        "Copy a sleeping machine into a new cloud session; the copy takes a few minutes, --wait waits until it is ready",
    ),
    (
        "delete <id>...",
        "Delete these machines and their disks now; one already deleted counts as deleted",
    ),
    (
        "delete --archived|--orphans|--sleeping [--older-than <age>] [--dry-run] [--confirm DELETE]",
        "Delete the machines of archived sessions, orphaned ones or sleeping ones (together: any of them), never a bot's; lists them only, until --confirm DELETE",
    ),
];

/// Why a machine sleeps or failed, in words; empty when there is nothing to say.
fn note(machine: &Value) -> String {
    if s(machine, "state") == Some("failed") {
        return s(machine, "error").unwrap_or("failed").to_string();
    }
    match s(machine, "stopReason") {
        Some("budget") => "compute refused by a budget".into(),
        Some("max_run") => "ran its longest with nobody using it".into(),
        Some("not_enabled") => "cloud machines are off for the organization".into(),
        Some("idle") => "idle".into(),
        Some("resize") => "restarting one size bigger".into(),
        Some(other) => other.into(),
        None => String::new(),
    }
}

/// The session's title, else the machine's name.
pub(crate) fn session(machine: &Value) -> String {
    s(machine, "title")
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| js_string(machine.get("name")))
}

/// What became of the machine's session, as Gateway says it; `none` is a machine with no session left.
pub(crate) fn session_state(machine: &Value) -> Option<&str> {
    s(machine, "sessionState").map(|state| if state == "none" { "no session" } else { state })
}

/// How long until `iso`, from `now`: `in 3d`, `in 5h`, `in 12m`, or `passed`.
fn until(iso: &str, now: f64) -> String {
    let Some(at) = parse_ms(iso) else {
        return iso.chars().take(10).collect();
    };
    let minutes = ((at - now) / 60_000.0).floor();
    if minutes <= 0.0 {
        "passed".into()
    } else if minutes >= 24.0 * 60.0 {
        format!("in {}d", (minutes / (24.0 * 60.0)).floor())
    } else if minutes >= 60.0 {
        format!("in {}h", (minutes / 60.0).floor())
    } else {
        format!("in {minutes}m")
    }
}

/// A machine Gateway no longer keeps: its disk expired, so nothing can wake it.
pub(crate) fn gone(id: &str) -> Error {
    CliError::hint(
        format!("{id} is gone: its disk expired or it was deleted, so it cannot be restored."),
        "`nexus machines` lists the machines you still have.",
    )
    .with_code("machine_gone")
    .into()
}

fn wake(id: &str, path: &str, cmd: &Cmd) -> Result<i32> {
    let machine = match cmd.core.call(Method::POST, &format!("{path}/wake"), None) {
        Ok(machine) => machine,
        Err(Error::Core(error)) if error.code.as_deref() == Some("cloud_machine_stopping") => {
            return Err(CliError::hint(
                format!("{id} is still going to sleep: it can wake once its disk is saved."),
                format!("Try again in a minute: `nexus machines wake {id}`."),
            )
            .with_code("cloud_machine_stopping")
            .into());
        }
        Err(Error::Core(error)) if matches!(error.status, 404 | 410) => return Err(gone(id)),
        Err(error) => return Err(error),
    };
    if s(&machine, "state") == Some("gone") {
        return Err(gone(id));
    }
    if cmd.json {
        return Ok(cmd.print(&machine));
    }
    cmd.out(format!(
        "{} {} is waking up: it starts again from its kept disk.",
        cmd.style.ok,
        js_string(machine.get("id"))
    ));
    Ok(0)
}

/// `--state <state>`, refused without a value.
fn state_filter<'a>(cmd: &'a Cmd) -> Result<Option<&'a str>> {
    if cmd.has("state") {
        return usage(
            "--state takes a state, such as ready or sleeping.",
            Some("`nexus machines` shows each machine's state."),
        );
    }
    Ok(cmd.flag("state"))
}

fn list_machines(cmd: &Cmd) -> Result<i32> {
    let style = cmd.style;
    let state = state_filter(cmd)?;
    let by_session = Pick {
        archived: cmd.has("archived"),
        orphans: cmd.has("orphans"),
        sleeping: false,
    };
    let answer = cmd.core.get("/v1/cloud/machines")?;
    let all = a(&answer, "machines");
    let mut machines: Vec<&Value> = if by_session.any() {
        pick(all, by_session)?
    } else {
        all.iter().collect()
    };
    machines.retain(|machine| state.is_none_or(|state| s(machine, "state") == Some(state)));
    let filtered = by_session.any() || state.is_some();
    if cmd.json {
        if !filtered {
            return Ok(cmd.print(&answer));
        }
        let mut kept = answer.clone();
        kept["machines"] = Value::Array(machines.into_iter().cloned().collect());
        return Ok(cmd.print(&kept));
    }
    if machines.is_empty() {
        cmd.out(if filtered {
            "No cloud machines match."
        } else {
            "No cloud machines. A cloud session in Nexus for desktop starts one."
        });
        return Ok(0);
    }
    let sessions = machines.iter().any(|machine| session_state(machine).is_some());
    let restorable = machines.iter().any(|machine| s(machine, "restorableUntil").is_some());
    let now = now_ms();
    let rows: Vec<Row> = machines
        .iter()
        .map(|machine| {
            let state = js_string(machine.get("state"));
            let asleep = matches!(state.as_str(), "sleeping" | "gone");
            let mut cells = vec![
                js_string(machine.get("id")),
                if state == "ready" { style.green(&state) } else { state },
            ];
            if sessions {
                cells.push(session_state(machine).unwrap_or("–").to_string());
            }
            cells.push(js_string(machine.get("size")));
            cells.push(ago(s(machine, "createdAt").unwrap_or_default()));
            if restorable {
                cells.push(s(machine, "restorableUntil").map_or_else(|| "–".into(), |at| until(at, now)));
            }
            cells.push(note(machine));
            cells.push(session(machine));
            Row {
                cells,
                muted: asleep,
                ..Row::default()
            }
        })
        .collect();
    let mut columns: Vec<Column> = vec![col("Id"), col("State")];
    if sessions {
        columns.push(col("Session state"));
    }
    columns.extend([col("Size"), col("Made")]);
    if restorable {
        columns.push(col("Restorable"));
    }
    columns.extend([col("Why"), flex("Session")]);
    cmd.lines(list(style, &columns, rows, None));
    Ok(0)
}

fn show(path: &str, cmd: &Cmd) -> Result<i32> {
    let machine = cmd.core.get(path)?;
    if cmd.json {
        return Ok(cmd.print(&machine));
    }
    let mut entries = vec![
        kv("Id", js_string(machine.get("id"))),
        kv("Session", session(&machine)),
        kv("State", js_string(machine.get("state"))),
    ];
    if let Some(state) = session_state(&machine) {
        entries.push(kv("Session state", state));
    }
    if let Some(at) = s(&machine, "sessionArchivedAt") {
        entries.push(kv("Archived", ago(at)));
    }
    entries.push(kv("Size", js_string(machine.get("size"))));
    entries.push(kv("Made", ago(s(&machine, "createdAt").unwrap_or_default())));
    if let Some(since) = s(&machine, "sleepingSince") {
        entries.push(kv("Asleep", ago(since)));
    }
    if let Some(at) = s(&machine, "restorableUntil") {
        entries.push(kv(
            "Restorable until",
            format!("{} ({})", when(at), until(at, now_ms())),
        ));
    }
    let why = note(&machine);
    if !why.is_empty() {
        entries.push(kv("Why", why));
    }
    entries.push(kv("Host", if t(&machine, "hostOnline") { "online" } else { "offline" }));
    cmd.lines(pairs(cmd.style, &entries));
    Ok(0)
}

pub fn machines_command(args: &[String], cmd: &Cmd) -> Result<i32> {
    let style = cmd.style;
    let action = args.first().map(String::as_str).unwrap_or("list");
    match action {
        "list" => list_machines(cmd),
        "delete" => delete_command(&args[1..], cmd),
        "clone" => clone_command(&args[1..], cmd),
        "show" | "sleep" | "wake" => {
            let Some(id) = args.get(1) else {
                return usage(
                    format!("Usage: nexus machines {action} <id>"),
                    Some("`nexus machines` lists your machines and their ids."),
                );
            };
            let path = format!("/v1/cloud/machines/{}", enc(id));
            match action {
                "wake" => wake(id, &path, cmd),
                "show" => show(&path, cmd),
                _ => {
                    let machine = cmd.core.call(Method::POST, &format!("{path}/sleep"), None)?;
                    if cmd.json {
                        return Ok(cmd.print(&machine));
                    }
                    cmd.out(format!(
                        "{} {} is going to sleep: its disk is kept and its running time stops.",
                        style.ok,
                        js_string(machine.get("id"))
                    ));
                    Ok(0)
                }
            }
        }
        other => usage(
            format!("Unknown command `nexus machines {other}`."),
            Some("Use list, show, sleep, wake, clone or delete."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::until;

    #[test]
    fn says_how_long_a_disk_is_still_kept() {
        let now = 1_800_000_000_000.0;
        let at = |minutes: f64| crate::style::iso(now + minutes * 60_000.0);
        assert_eq!(until(&at(3.0 * 24.0 * 60.0 + 30.0), now), "in 3d");
        assert_eq!(until(&at(5.0 * 60.0 + 59.0), now), "in 5h");
        assert_eq!(until(&at(12.5), now), "in 12m");
        assert_eq!(until(&at(-1.0), now), "passed");
    }
}
