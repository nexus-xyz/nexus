//! The fake Gateway's routes for a plan bot's conversation sign-in ([`FakeGateway::serve_bot_conversations`]):
//!
//! - `GET /v1/bots/plan/sign-ins`: each bot that still waits for its sign-in, with its reservation once made, and
//!   `legacyWaiting`. Before the fake serves conversations, 404, as a Gateway without them.
//! - `POST /v1/bots/{id}/conversation/sign-in`: reserves generation 1, creates its machine marked
//!   `managedBy: bot_conversation`, and answers `{generation, machineId, accountId}`.
//! - `POST /v1/bots/{id}/conversation/signed-in`: records the acknowledgement; the bot leaves the list.
//!
//! Tests can also list plan workers ([`FakeGateway::list_worker`]) and change how a reservation is listed once made
//! ([`FakeGateway::relist_reserved`]).

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{FakeGateway, Shared, make_machine, refusal};

/// What the fake keeps of the conversations it serves.
#[derive(Debug, Default)]
pub(super) struct Conversations {
    /// Each bot's sign-in still to do: None before its reservation, else `(generation, machine, account)`.
    pub(super) waiting: HashMap<String, Option<(u32, String, String)>>,
    pub(super) legacy_waiting: bool,
    /// The acknowledgements, by bot.
    pub(super) signed_in: HashMap<String, Value>,
    /// Bots whose reservation, once made, the list shows otherwise: true as a worker's entry only, false unreserved.
    /// The acknowledgement still takes it, so only the app's own check stops it.
    pub(super) relist: HashMap<String, bool>,
    /// Plan workers listed as well: `(bot, machine)`. Each is session [`WORKER_SESSION`] on account `c_0`.
    pub(super) workers: Vec<(String, String)>,
    /// The workers' acknowledgements, by `bot/session`.
    pub(super) workers_signed_in: HashMap<String, Value>,
    /// A reservation makes its machine without `managedBy` ([`FakeGateway::reserve_unmarked`]).
    pub(super) unmarked: bool,
}

/// The session of every plan worker the fake lists.
pub const WORKER_SESSION: &str = "cs_worker";

impl FakeGateway {
    /// From now on the fake serves conversations: `bots` wait for their sign-in, and `legacy_waiting` says whether a
    /// run of a bot that still runs per message waits for the plan.
    pub fn serve_bot_conversations(&self, bots: &[&str], legacy_waiting: bool) {
        if let Ok(mut slot) = self.shared.conversations.lock() {
            *slot = Some(Conversations {
                waiting: bots.iter().map(|bot| (bot.to_string(), None)).collect(),
                legacy_waiting,
                ..Default::default()
            });
        }
    }

    /// Once bot `bot`'s reservation is made, the list shows it as a worker's entry only (`as_worker`) or unreserved.
    pub fn relist_reserved(&self, bot: &str, as_worker: bool) {
        if let Ok(mut slot) = self.shared.conversations.lock()
            && let Some(conversations) = slot.as_mut()
        {
            conversations.relist.insert(bot.to_string(), as_worker);
        }
    }

    /// From now on a reservation makes its machine without `managedBy`, so Gateway's machine read does not mark it.
    pub fn reserve_unmarked(&self) {
        if let Ok(mut slot) = self.shared.conversations.lock()
            && let Some(conversations) = slot.as_mut()
        {
            conversations.unmarked = true;
        }
    }

    /// The list also names plan worker machine `machine` of bot `bot`, waiting for its sign-in.
    pub fn list_worker(&self, bot: &str, machine: &str) {
        if let Ok(mut slot) = self.shared.conversations.lock()
            && let Some(conversations) = slot.as_mut()
        {
            conversations.workers.push((bot.to_string(), machine.to_string()));
        }
    }

    /// Bot `bot`'s acknowledged sign-in (`{generation, machineId, accountId}`), once the app sent it.
    pub fn bot_signed_in(&self, bot: &str) -> Option<Value> {
        let slot = self.shared.conversations.lock().ok()?;
        slot.as_ref()?.signed_in.get(bot).cloned()
    }

    /// Plan worker `session` of bot `bot`'s acknowledged sign-in (`{machineId, accountId}`), once the app sent it.
    pub fn worker_signed_in(&self, bot: &str, session: &str) -> Option<Value> {
        let slot = self.shared.conversations.lock().ok()?;
        slot.as_ref()?
            .workers_signed_in
            .get(&format!("{bot}/{session}"))
            .cloned()
    }
}

/// One of the routes above, by the path's segments after `/v1/bots`.
pub(super) async fn call(shared: &Shared, method: &str, segments: &[&str], body: &Value) -> (u16, Value) {
    let served = shared.conversations.lock().is_ok_and(|slot| slot.is_some());
    if !served {
        return refusal(404, "not_found", "No such route.");
    }
    match (method, segments) {
        ("GET", ["plan", "sign-ins"]) => (200, list(shared)),
        ("POST", [bot, "conversation", "sign-in"]) => reserve(shared, bot, body).await,
        ("POST", [bot, "conversation", "signed-in"]) => acknowledge(shared, bot, body),
        ("POST", [bot, "workers", session, "signed-in"]) => acknowledge_worker(shared, bot, session, body),
        _ => refusal(404, "not_found", "No such route."),
    }
}

fn list(shared: &Shared) -> Value {
    let slot = shared.conversations.lock();
    let Some(conversations) = slot.as_ref().ok().and_then(|slot| slot.as_ref()) else {
        return json!({});
    };
    list_of(conversations)
}

/// The list `conversations` stand for, in Gateway's shape (the client's `plan_sign_ins.json` fixture).
fn list_of(conversations: &Conversations) -> Value {
    let mut entries: Vec<Value> = conversations
        .waiting
        .iter()
        .map(|(bot, reserved)| match (reserved, conversations.relist.get(bot)) {
            // Not reserved yet: Gateway names the generation it will reserve, with no machine or account.
            (None, _) | (Some(_), Some(false)) => json!({
                "kind": "generation", "botId": bot, "generation": 1, "machineId": null, "accountId": null,
                "enrolled": true
            }),
            (Some((_, machine, account)), Some(true)) => json!({
                "kind": "worker", "botId": bot, "workerSessionId": WORKER_SESSION, "machineId": machine,
                "accountId": account, "enrolled": true
            }),
            (Some((generation, machine, account)), None) => json!({
                "kind": "generation", "botId": bot, "generation": generation, "machineId": machine, "accountId": account,
                "enrolled": true
            }),
        })
        .collect();
    entries.extend(conversations.workers.iter().map(|(bot, machine)| {
        json!({
            "kind": "worker", "botId": bot, "workerSessionId": WORKER_SESSION, "machineId": machine, "accountId": "c_0",
            "enrolled": true
        })
    }));
    // Gateway's key for the list is `entries` (its `SignIns`); the client reads that name only.
    json!({ "entries": entries, "legacyWaiting": conversations.legacy_waiting })
}

/// Gateway's shape for a sign-in's body, as its refusals name it.
const SIGN_IN_SHAPE: &str = "a sign-in is { accountId }";

/// Gateway's checks of a sign-in's body: any field but `accountId` is refused, and `accountId` is required.
fn sign_in_account(body: &Value) -> Result<String, (u16, Value)> {
    let fields = body.as_object().into_iter().flat_map(|object| object.keys());
    if let Some(field) = fields.into_iter().find(|field| field.as_str() != "accountId") {
        let message = format!("unknown field {field}: {SIGN_IN_SHAPE}");
        return Err(refusal(400, "invalid_request", &message));
    }
    match body["accountId"].as_str().map(str::trim) {
        Some(account) if !account.is_empty() => Ok(account.to_string()),
        _ => Err(refusal(
            400,
            "invalid_request",
            &format!("accountId is required: {SIGN_IN_SHAPE}"),
        )),
    }
}

async fn reserve(shared: &Shared, bot: &str, body: &Value) -> (u16, Value) {
    let account = match sign_in_account(body) {
        Ok(account) => account,
        Err(refused) => return refused,
    };
    let known = shared
        .conversations
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().and_then(|c| c.waiting.get(bot).cloned()));
    let reserved = match known {
        Some(Some(reserved)) => reserved,
        Some(None) => {
            let made = make_machine(shared, &json!({ "sessionId": format!("cs_conv_{bot}"), "title": null })).await;
            let (status, machine) = made;
            if status != 201 && status != 202 {
                return (status, machine);
            }
            let id = machine["id"].as_str().unwrap_or_default().to_string();
            let unmarked = shared
                .conversations
                .lock()
                .is_ok_and(|slot| slot.as_ref().is_some_and(|c| c.unmarked));
            if !unmarked && let Ok(mut managed) = shared.managed.lock() {
                managed.insert(id.clone(), "bot_conversation".into());
            }
            (1u32, id, account)
        }
        None => return refusal(404, "not_found", "No sign-in waits for this bot."),
    };
    if let Ok(mut slot) = shared.conversations.lock()
        && let Some(conversations) = slot.as_mut()
    {
        conversations.waiting.insert(bot.to_string(), Some(reserved.clone()));
    }
    let (generation, machine, account) = reserved;
    (
        200,
        json!({ "generation": generation, "machineId": machine, "accountId": account }),
    )
}

fn acknowledge(shared: &Shared, bot: &str, body: &Value) -> (u16, Value) {
    let Ok(mut slot) = shared.conversations.lock() else {
        return refusal(500, "internal", "The fake's lock failed.");
    };
    let Some(conversations) = slot.as_mut() else {
        return refusal(404, "not_found", "No such route.");
    };
    let Some(Some((generation, machine, account))) = conversations.waiting.get(bot).cloned() else {
        return refusal(409, "not_reserved", "No reservation waits for this bot.");
    };
    let same = body["generation"] == json!(generation)
        && body["machineId"] == json!(machine)
        && body["accountId"] == json!(account);
    if !same {
        return refusal(409, "stale_sign_in", "That is not the bot's current reservation.");
    }
    conversations.waiting.remove(bot);
    conversations.signed_in.insert(bot.to_string(), body.clone());
    (200, json!({}))
}

/// `POST …/workers/{session}/signed-in {machineId, accountId}`: the worker must be listed with that machine, on `c_0`.
fn acknowledge_worker(shared: &Shared, bot: &str, session: &str, body: &Value) -> (u16, Value) {
    let Ok(mut slot) = shared.conversations.lock() else {
        return refusal(500, "internal", "The fake's lock failed.");
    };
    let Some(conversations) = slot.as_mut() else {
        return refusal(404, "not_found", "No such route.");
    };
    let listed = conversations.workers.iter().position(|(owner, machine)| {
        owner == bot && session == WORKER_SESSION && body["machineId"] == json!(machine) && body["accountId"] == "c_0"
    });
    let Some(at) = listed else {
        return refusal(409, "stale_sign_in", "That is not the worker's reservation.");
    };
    conversations.workers.remove(at);
    conversations
        .workers_signed_in
        .insert(format!("{bot}/{session}"), body.clone());
    (200, json!({ "sessionId": session, "state": "opened" }))
}

#[cfg(test)]
#[path = "fake_gateway_bot_conversation_tests.rs"]
mod tests;
