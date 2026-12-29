//! Gateway's agent action relay ([`nexus_client::actions`]), behind its switch `features.actionRelay`. With the switch
//! off or absent, nothing here sends a request beyond the account read, and every caller keeps its old behavior.
//!
//! Three users share it:
//! - [`inbox`]: on the person's computer, the items of kind `action` that Gateway queued for its local sessions.
//!   [`inbox::handle_action_item`] runs one; [`Workbench::run_action_inbox`] reads the queue.
//! - `orchestra::relayed`: on a cloud machine, `find_app_action` and `do_app_action` over `/v1/actions`.
//! - `linked::cloud`: `archive_session` on a cloud child goes through the relay as `session.archive`.

pub mod inbox;

use std::time::Duration;

use serde_json::{Value, json};

use crate::linked::{OrchCode, OrchError};
use nexus_client::actions as routes;

/// How long a check of the switch waits for the account before it reads the relay as off.
const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether Gateway relays actions now: the account answer says `features.actionRelay: true`. No client, no answer in
/// time, or an error: no.
pub(crate) async fn served(gateway: Option<&nexus_client::Client>) -> bool {
    let Some(gateway) = gateway else {
        return false;
    };
    tokio::time::timeout(ACCOUNT_TIMEOUT, gateway.get(nexus_client::account::TENANT))
        .await
        .is_ok_and(|answer| answer.is_ok_and(|me| routes::served(&me)))
}

/// Asks Gateway to run `action` on `target` with `args` (`POST /v1/actions`). Gateway's `refused` answer and its HTTP
/// refusals are both an error with Gateway's reason as the code.
pub(crate) async fn act(
    gateway: &nexus_client::Client,
    action: &str,
    target: Vec<String>,
    args: Value,
) -> Result<Value, OrchError> {
    let body = json!({"action": action, "target": target, "args": args});
    let answer = gateway.post(routes::ACTIONS, body).await.map_err(gateway_error)?;
    refused(answer)
}

/// Gateway's answer to an action request, with `refused` as an error.
pub(crate) fn refused(answer: Value) -> Result<Value, OrchError> {
    if answer["status"] != "refused" {
        return Ok(answer);
    }
    let reason = answer["reason"].as_str().unwrap_or("failed").to_string();
    let message = answer["message"]
        .as_str()
        .filter(|message| !message.trim().is_empty())
        .map_or_else(|| format!("Gateway refused the action: {reason}."), str::to_string);
    Err(refusal(&reason, message))
}

/// A refusal with Gateway's `reason`: the codes the engine has keep theirs, the rest are `failed`.
pub(crate) fn refusal(reason: &str, message: String) -> OrchError {
    let code = match reason {
        "ui_unavailable" => OrchCode::UiUnavailable,
        "unknown_action" => OrchCode::UnknownAction,
        "unsupported" => OrchCode::Unsupported,
        "not_own" => OrchCode::NotOwned,
        _ => OrchCode::Failed,
    };
    let mut error = OrchError::new(code, message);
    error.gateway_code = Some(reason.to_string());
    error
}

/// A failed Gateway call as an error, Gateway's code kept.
pub(crate) fn gateway_error(error: nexus_client::Error) -> OrchError {
    match error {
        nexus_client::Error::Core(core) => {
            let reason = core.code.clone().unwrap_or_else(|| "failed".into());
            refusal(&reason, core.message.clone())
        }
        error @ nexus_client::Error::Transport(_) => {
            OrchError::new(OrchCode::Failed, format!("Nexus Gateway did not answer: {error}"))
        }
    }
}

/// What an agent reads when the request waits: on the person's approval, or on the computer that runs the targets.
pub(crate) fn waiting_words(status: &str) -> Option<&'static str> {
    match status {
        "awaiting_approval" => Some(
            "It waits for the person: they got a notification to approve or deny it. Nothing changed yet. Check it \
             later with do_app_action id app.action_status and args {\"id\": <this id>}.",
        ),
        "queued" => Some(
            "It waits for the person's computer, which runs it when Nexus runs there. Nothing changed yet. Check it \
             later with do_app_action id app.action_status and args {\"id\": <this id>}.",
        ),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod fake_gateway;
