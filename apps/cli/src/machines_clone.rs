//! `nexus machines clone <id> [--title <text>] [--wait]`: copy a sleeping machine into a new cloud session, through
//! `POST /v1/cloud/machines/{id}/clone`. Gateway answers at once (202) with the new session's id and its machine, which
//! stays `queued` or `creating` for a few minutes while the copy is made. `--wait` polls that machine until it is
//! `ready`, or fails when it is `failed` or `gone`.
//!
//! A Gateway from before cloning answers the route 404 or 405. A 404 is also a machine that is missing or not yours,
//! so a 404 reads the machine once: when Gateway knows it, the route is the missing part.

use std::time::{Duration, Instant};

use reqwest::Method;
use serde_json::{Value, json};

use crate::cli::Cmd;
use crate::client::enc;
use crate::error::{CliError, Error, Result, Transport, usage};
use crate::json::s;
use crate::machines::gone;

/// How long `--wait` waits for the new machine.
const WAIT_LIMIT: Duration = Duration::from_secs(15 * 60);
/// The delay between two reads of the new machine.
const POLL: Duration = Duration::from_secs(5);
/// The most reads `--wait` makes: [`WAIT_LIMIT`] at one read per [`POLL`]. Tests poll without a delay, so the count
/// ends a wait there, not the clock.
const POLLS: u64 = WAIT_LIMIT.as_secs() / POLL.as_secs();

/// This Gateway has no clone route yet.
fn unavailable() -> Error {
    CliError::hint(
        "This Gateway cannot clone machines yet.",
        "Ask your administrator to update Nexus Gateway.",
    )
    .with_code("machines_clone_unavailable")
    .into()
}

/// Gateway's refusal of a clone, in plain words.
fn refusal(id: &str, path: &str, error: Error, cmd: &Cmd) -> Error {
    let Error::Core(core) = &error else {
        return error;
    };
    match (core.status, core.code.as_deref()) {
        (_, Some("cloud_machine_running")) => CliError::hint(
            format!("{id} is running: only a sleeping machine can be cloned."),
            format!("Put it to sleep first with `nexus machines sleep {id}`, then clone it again."),
        )
        .with_code("cloud_machine_running")
        .into(),
        (_, Some("cloud_clone_unsupported")) => CliError::hint(
            format!("{id} cannot be cloned: its cloud provider does not copy machines."),
            "Start a new cloud session in Nexus for desktop instead.",
        )
        .with_code("cloud_clone_unsupported")
        .into(),
        (410, _) | (_, Some("cloud_machine_gone")) => gone(id),
        (405, _) => unavailable(),
        (404, _) => match cmd.core.get(path) {
            Ok(_) => unavailable(),
            Err(Error::Core(read)) if read.status == 404 => CliError::hint(
                format!("You have no machine {id}."),
                "`nexus machines` lists your machines and their ids.",
            )
            .with_code("machine_not_found")
            .into(),
            Err(_) => error,
        },
        _ => error,
    }
}

/// The new machine failed or is gone, so the clone will not finish.
fn failed(id: &str, machine: &Value) -> Error {
    let state = s(machine, "state").unwrap_or("failed");
    CliError::hint(
        match s(machine, "error").filter(|why| !why.is_empty()) {
            Some(why) => format!("The clone failed: {id} is {state}: {why}"),
            None => format!("The clone failed: {id} is {state}."),
        },
        "Delete it with `nexus machines delete` and clone again.",
    )
    .with_code("machine_clone_failed")
    .into()
}

/// What `--wait` does with the new machine's state: done when `ready`, an error when `failed` or `gone`.
fn settled(id: &str, machine: &Value) -> Option<Result<()>> {
    match s(machine, "state") {
        Some("ready") => Some(Ok(())),
        Some("failed" | "gone") => Some(Err(failed(id, machine))),
        _ => None,
    }
}

/// Read the new machine until it settles; the machine as it is then.
fn wait_ready(id: &str, first: Value, cmd: &Cmd) -> Result<Value> {
    if let Some(done) = settled(id, &first) {
        return done.map(|()| first);
    }
    let path = format!("/v1/cloud/machines/{}", enc(id));
    let poll = cmd.ctx.poll_ms.map_or(POLL, Duration::from_millis);
    let started = Instant::now();
    let waiting = format!("Waiting for {id} to be ready…");
    let waited = (|| -> Result<Option<Value>> {
        for _ in 0..POLLS {
            if started.elapsed() >= WAIT_LIMIT {
                break;
            }
            cmd.ctx.io.progress(Some(&waiting));
            std::thread::sleep(poll);
            let machine = match cmd.core.get(&path) {
                Ok(machine) => machine,
                // A dropped connection or a slow answer: read again, so one reset does not end the wait.
                Err(Error::Transport(Transport::Unreachable(_) | Transport::Timeout)) => continue,
                Err(Error::Core(core)) if matches!(core.status, 404 | 410) => {
                    return Err(failed(id, &json!({ "state": "gone" })));
                }
                Err(error) => return Err(error),
            };
            if let Some(done) = settled(id, &machine) {
                return done.map(|()| Some(machine));
            }
        }
        Ok(None)
    })();
    cmd.ctx.io.progress(None);
    waited?.ok_or_else(|| {
        CliError::hint(
            format!("{id} is not ready after {} minutes.", WAIT_LIMIT.as_secs() / 60),
            format!("`nexus machines show {id}` shows its state."),
        )
        .with_code("machine_clone_timeout")
        .into()
    })
}

pub fn clone_command(args: &[String], cmd: &Cmd) -> Result<i32> {
    let Some(id) = args.first() else {
        return usage(
            "Usage: nexus machines clone <id> [--title <text>] [--wait]",
            Some("`nexus machines` lists your machines and their ids."),
        );
    };
    if cmd.has("title") {
        return usage(
            "--title takes the new session's title.",
            Some("Leave it out to keep the machine's session title."),
        );
    }
    let path = format!("/v1/cloud/machines/{}", enc(id));
    let body = cmd
        .flag("title")
        .map_or_else(|| json!({}), |title| json!({ "title": title }));
    let answer = cmd
        .core
        .call(Method::POST, &format!("{path}/clone"), Some(body))
        .map_err(|error| refusal(id, &path, error, cmd))?;
    let session = s(&answer, "sessionId").unwrap_or_default().to_string();
    let machine = answer.get("machine").cloned().unwrap_or(Value::Null);
    let new_id = s(&machine, "id").unwrap_or_default().to_string();
    if !cmd.json {
        cmd.out(format!(
            "{} Cloning {id} into session {session}, on machine {new_id}.",
            cmd.style.ok
        ));
    }
    if !cmd.has("wait") {
        if cmd.json {
            return Ok(cmd.print(&answer));
        }
        cmd.out(cmd.style.dim(&format!(
            "The copy takes a few minutes. `nexus machines show {new_id}` shows its state; --wait waits for it."
        )));
        return Ok(0);
    }
    if new_id.is_empty() {
        return Err(CliError::new("Gateway did not say which machine the clone runs on.").into());
    }
    let ready = wait_ready(&new_id, machine, cmd)?;
    if cmd.json {
        return Ok(cmd.print(&ready));
    }
    cmd.out(format!(
        "{} {new_id} is ready: session {session} runs on a copy of {id}.",
        cmd.style.ok
    ));
    Ok(0)
}
