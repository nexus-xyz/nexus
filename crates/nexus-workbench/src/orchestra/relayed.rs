//! `find_app_action` and `do_app_action` on a cloud machine, over Gateway's action relay
//! ([`crate::action_relay`]): the person's Nexus app is not on this machine, so Gateway runs each action, or queues it
//! for the person's computer, as the person's grants for cloud sessions and bots allow. Offered instead of the local
//! catalog only while Gateway serves the relay (`features.actionRelay`); a local engine never uses it.
//!
//! The policy gate holds as for the local catalog: the caller is in the signed-in organization, and only reads run in
//! Plan mode.

use serde_json::{Map, Value, json};

use crate::Workbench;
use crate::action_relay::{self, gateway_error, refused, waiting_words};
use crate::app_actions::{self, ActionQuery, Tier};
use crate::linked::{OrchCode, OrchError};
use nexus_client::actions as routes;

/// The read of an earlier request's state: `{"id": "act_…"}`. Not in Gateway's catalog; the engine answers it.
pub const STATUS: &str = "app.action_status";

/// The keys under which the engine's arguments name their targets, which the relay moves to `target`.
const TARGET_KEYS: [&str; 3] = ["session_ids", "session_id", "project_ids"];

/// Answers `find_app_action` or `do_app_action` for session `caller` with `gateway`, the machine's client (with the
/// bot turn's header when the call is a turn's).
pub(crate) async fn call(
    workbench: &Workbench,
    caller: &str,
    gateway: Option<nexus_client::Client>,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Value, OrchError> {
    let Some(gateway) = gateway else {
        return Err(OrchError::new(
            OrchCode::Failed,
            "App actions from a cloud machine need it signed in to Nexus.",
        ));
    };
    match name {
        super::actions::FIND => find(&gateway, app_actions::query_arg(args)?).await,
        _ => run(workbench, caller, &gateway, args).await,
    }
}

async fn find(gateway: &nexus_client::Client, query: Option<&str>) -> Result<Value, OrchError> {
    let catalog = gateway.get(routes::CATALOG).await.map_err(gateway_error)?;
    let query = ActionQuery::new(query);
    let actions: Vec<Value> = catalog["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|action| {
            let id = action["id"].as_str().unwrap_or_default();
            query
                .score(id, action["summary"].as_str().unwrap_or_default())
                .is_some()
        })
        .map(|action| {
            let mut shown = Map::new();
            for key in ["id", "summary", "class", "tier", "args", "granted", "reason", "message"] {
                if let Some(value) = action.get(key).filter(|value| !value.is_null()) {
                    shown.insert(key.into(), value.clone());
                }
            }
            Value::Object(shown)
        })
        .collect();
    Ok(json!({ "actions": actions, "status_action": STATUS }))
}

async fn run(
    workbench: &Workbench,
    caller: &str,
    gateway: &nexus_client::Client,
    args: &Map<String, Value>,
) -> Result<Value, OrchError> {
    let Some(id) = args.get("id").and_then(Value::as_str) else {
        return Err(OrchError::new(
            OrchCode::BadInput,
            "id is an action id from find_app_action.",
        ));
    };
    let call_args = app_actions::args_object(args.get("args").unwrap_or(&Value::Null))?;
    if id == STATUS {
        let request = call_args.get("id").and_then(Value::as_str).unwrap_or_default();
        if request.is_empty() {
            return Err(OrchError::new(
                OrchCode::BadInput,
                "args.id is the id do_app_action answered.",
            ));
        }
        return answer(gateway.get(&routes::action(request)).await.map_err(gateway_error)?);
    }
    // An action the engine knows as a read runs in Plan mode; any other may change something.
    let tier = app_actions::action(id).map_or(Tier::Reversible, |action| action.tier);
    gate(workbench, caller, tier)?;
    let (target, rest) = split_target(call_args);
    let done = action_relay::act(gateway, id, target, Value::Object(rest)).await?;
    answer(done)
}

/// Gateway's answer as the agent reads it: done with its result, or the wait with what to do next.
fn answer(done: Value) -> Result<Value, OrchError> {
    let done = refused(done)?;
    let status = done["status"].as_str().unwrap_or_default();
    let mut answer = json!({"status": status, "id": done["id"]});
    if !done["result"].is_null() {
        answer["result"] = done["result"].clone();
    }
    if let Some(next) = waiting_words(status) {
        answer["next"] = next.into();
    }
    Ok(answer)
}

/// The targets out of the engine's arguments, as the relay takes them, and the arguments left.
pub(crate) fn split_target(mut args: Map<String, Value>) -> (Vec<String>, Map<String, Value>) {
    let mut target = Vec::new();
    for key in TARGET_KEYS {
        match args.remove(key) {
            Some(Value::String(id)) => target.push(id),
            Some(Value::Array(ids)) => target.extend(ids.iter().filter_map(Value::as_str).map(str::to_string)),
            _ => {}
        }
    }
    (target, args)
}

/// The policy gate of the local catalog ([`super::actions`]): the caller is in the signed-in organization, and only a
/// read runs in Plan mode.
fn gate(workbench: &Workbench, caller: &str, tier: Tier) -> Result<(), OrchError> {
    let record = workbench.record(caller)?;
    if !workbench.in_scope(&record.scope) {
        return Err(OrchError::new(
            OrchCode::OrgMismatch,
            "This session is not in the organization Nexus is signed in to.",
        ));
    }
    if tier != Tier::Read {
        workbench.check_plan_mutation(&record, "change the Nexus app")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "relayed_tests.rs"]
mod tests;
