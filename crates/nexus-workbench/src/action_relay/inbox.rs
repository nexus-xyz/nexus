//! The computer inbox's `action` items: an action that a cloud session or a bot run asked Gateway to run on this
//! computer's local sessions. Gateway checked the actor's grants; this computer checks that every target is the
//! signed-in person's own here ([`Owned`]), runs the action as an outside client does
//! ([`Workbench::run_app_action_outside`]), and acks the item with what happened.
//!
//! [`handle_action_item`] is one item, a plain function so any reader of the inbox can call it.
//! [`run`] is this engine's reader: it long-polls `GET /v1/computers/{id}/inbox` while
//! Gateway serves the relay, and leaves items of other kinds where they are.

use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::Workbench;
use crate::app_actions::{self, Owned, Targets};
use crate::linked::OrchCode;
use nexus_client::actions as routes;

/// The state actions the relay may run, as Gateway knows them. Any other id is `unknown_action`.
pub const STATE: [&str; 10] = [
    "session.archive",
    "session.restore",
    "session.pin",
    "session.rename",
    "session.snooze",
    "session.stop",
    "session.mark_read",
    "project.archive",
    "project.restore",
    "project.pin",
];

/// The window actions the relay may run. Each needs a Nexus window open here.
pub const WINDOW: [&str; 3] = ["session.open", "settings.open", "project.fold"];

/// How long Gateway may hold an inbox read open while nothing is queued.
const LONG_POLL_SECS: u64 = 25;
/// How long to wait before the switch is read again while it is off, or Gateway has no inbox for this computer.
const IDLE: Duration = Duration::from_secs(300);
/// How long to wait after a failed read.
const RETRY: Duration = Duration::from_secs(20);
/// The least time between two reads, so a Gateway that answers at once never makes a busy loop.
const PACE: Duration = Duration::from_secs(1);

fn refused(reason: &str, message: impl Into<String>) -> Value {
    json!({"status": "refused", "reason": reason, "message": message.into()})
}

/// Runs one `action` item's `payload` (`{requestId, action, targets, args, actor}`) and answers the ack's `result`:
/// `{"status": "done", "result"}` or `{"status": "refused", "reason", "message"}`. Blocking: it reads the store, or
/// waits for a window.
pub fn handle_action_item(workbench: &Workbench, payload: &Value) -> Value {
    let Some(id) = payload["action"].as_str() else {
        return refused("bad_input", "The item names no action.");
    };
    let relayable = STATE.contains(&id) || WINDOW.contains(&id);
    if !relayable || app_actions::action(id).is_none() {
        return refused(
            "unknown_action",
            format!("This computer does not run {id} for the relay."),
        );
    }
    let targets: Vec<String> = match payload.get("targets") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(ids)) => match ids
            .iter()
            .map(|id| id.as_str().map(str::to_string))
            .collect::<Option<Vec<String>>>()
        {
            Some(ids) => ids,
            None => return refused("bad_input", "Each target is an id."),
        },
        Some(_) => return refused("bad_input", "targets is a list of ids."),
    };
    let args = match payload.get("args") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(args)) => args.clone(),
        Some(_) => return refused("bad_input", "args is one JSON object."),
    };
    if let Err(answer) = own_each(workbench, id, &targets) {
        return answer;
    }
    let args = match engine_args(id, targets, args) {
        Ok(args) => args,
        Err(message) => return refused("bad_input", message),
    };
    // A window action runs in the window focused last; with none open it is `ui_unavailable`, with the hint to send
    // the person a notification instead.
    let actor = payload
        .pointer("/actor/name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("An agent");
    match workbench.run_app_action_outside(actor, id, &Value::Object(args)) {
        Ok(mut done) => {
            let mut result = done["result"].take();
            if let (Some(token), Value::Object(fields)) = (done["undo"].as_str(), &mut result) {
                fields.insert("undo".into(), token.into());
            }
            json!({"status": "done", "result": result})
        }
        // The relay's refusal has one `message`: a refusal with a `fix` keeps it, so the agent hears what would work.
        Err(error) => {
            let message = match &error.fix {
                Some(fix) => format!("{} {fix}", error.message),
                None => error.message,
            };
            refused(reason(error.code), message)
        }
    }
}

/// The relay's refusal reason for an engine code.
fn reason(code: OrchCode) -> &'static str {
    match code {
        OrchCode::UiUnavailable => "ui_unavailable",
        OrchCode::NotOwned | OrchCode::NotYourSession => "not_own",
        OrchCode::UnknownAction => "unknown_action",
        OrchCode::Unsupported => "unsupported",
        OrchCode::BadInput => "bad_input",
        OrchCode::PolicyLocked => "policy_locked",
        _ => "failed",
    }
}

/// Every target is the person's own in this store: a session someone else owns is `not_own`, one that is not here
/// (or is hidden from the signed-in organization) `not_found`. Found before anything runs.
fn own_each(workbench: &Workbench, id: &str, targets: &[String]) -> Result<(), Value> {
    let owned = Owned::new(workbench);
    for target in targets {
        let found = if id.starts_with("project.") {
            owned.project(target).map(drop)
        } else {
            owned.session(target).map(drop)
        };
        match found {
            Ok(()) => {}
            Err(error) if error.code == OrchCode::NotOwned => return Err(refused("not_own", error.message)),
            Err(error) => return Err(refused("not_found", error.message)),
        }
    }
    Ok(())
}

/// The engine's arguments for `id`: the targets go back under the key its schema names.
pub(crate) fn engine_args(
    id: &str,
    targets: Vec<String>,
    mut args: Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    for key in ["session_ids", "session_id", "project_ids"] {
        args.remove(key);
    }
    match id {
        "settings.open" if !targets.is_empty() => return Err("settings.open takes no target.".into()),
        "settings.open" => {}
        "session.rename" | "session.open" => {
            let [target] = <[String; 1]>::try_from(targets).map_err(|_| format!("{id} takes one target."))?;
            args.insert("session_id".into(), target.into());
        }
        _ if id.starts_with("project.") => {
            args.insert("project_ids".into(), targets.into());
        }
        _ => {
            args.insert("session_ids".into(), targets.into());
        }
    }
    Ok(args)
}

/// One inbox item, as `GET /v1/computers/{id}/inbox` lists it.
fn items(answer: &Value) -> Vec<Value> {
    answer["items"].as_array().cloned().unwrap_or_default()
}

/// One read of this computer's inbox with `gateway`: runs each `action` item on `workbench` and acks it. Answers how
/// long to wait before the next read.
pub async fn read_once(workbench: &Workbench, gateway: &nexus_client::Client, computer: &str) -> Duration {
    let answer = match gateway.get(&routes::inbox(computer, LONG_POLL_SECS)).await {
        Ok(answer) => answer,
        Err(nexus_client::Error::Core(core))
            if nexus_client::error::not_offered(core.status, core.code.as_deref())
                || core.code.as_deref() == Some("computer_not_found") =>
        {
            return IDLE;
        }
        Err(error) => {
            crate::linked::local_child::log(format_args!("the action inbox could not be read: {error}"));
            return RETRY;
        }
    };
    for item in items(&answer) {
        let (Some(item_id), Some("action")) = (item["id"].as_str(), item["kind"].as_str()) else {
            continue;
        };
        let workbench = workbench.clone();
        let payload = item["payload"].clone();
        let result = nexus_task::spawn_blocking(move || handle_action_item(&workbench, &payload))
            .await
            .unwrap_or_else(|error| refused("failed", error.to_string()));
        let path = routes::inbox_ack(computer, item_id);
        if let Err(error) = gateway.post(&path, json!({ "result": result })).await {
            // Unacked, Gateway lists it again, and the next read runs it again.
            crate::linked::local_child::log(format_args!("an action item could not be acked: {error}"));
        }
    }
    PACE
}

/// Reads `workbench`'s inbox while Gateway serves the relay and its host is signed in; reads the switch again every
/// [`IDLE`] while it is off. Runs until the host drops it.
pub async fn run(workbench: &Workbench) {
    loop {
        let gateway = workbench.inner.host.bots_gateway();
        let wait = match (super::served(gateway.as_ref()).await, gateway, workbench.computer_id()) {
            (true, Some(gateway), Ok(computer)) => serve(workbench, &gateway, &computer).await,
            _ => IDLE,
        };
        tokio::time::sleep(wait).await;
    }
}

/// Reads the inbox until a read says to rest, or [`IDLE`] passed: then the switch is read again.
async fn serve(workbench: &Workbench, gateway: &nexus_client::Client, computer: &str) -> Duration {
    let until = tokio::time::Instant::now() + IDLE;
    loop {
        let wait = read_once(workbench, gateway, computer).await;
        if wait != PACE || tokio::time::Instant::now() >= until {
            return wait;
        }
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
#[path = "inbox_tests.rs"]
mod tests;
