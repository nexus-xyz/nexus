//! A computer request that came over the device link (LINK.md, Messages): the same JSON the phone seals for
//! `/v1/computers/{id}/requests`, now in the clear inside the link, from the phone the link verified. It runs through
//! the mailbox's code: the same reservation by id, the same admission and the same handlers. Its reply is the JSON the
//! computer seals today, sent back on the link.

use super::worker::{bounded, hash};
use super::*;
use serde_json::{Value, json};

/// The request body, as the phone seals it today.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body {
    version: u8,
    kind: String,
    scope: Scope,
    computer_id: String,
    id: String,
    sender_device_id: String,
    runner_device_id: String,
    generation: i64,
    issued_at: i64,
    expires_at: i64,
    operation: Operation,
}

fn refused(code: &str, message: &str) -> Outcome {
    Outcome::Refused {
        code: code.into(),
        message: message.into(),
    }
}

impl Api {
    /// Answers `body` from `phone`. Returns the reply JSON for the link's `reply`.
    pub(crate) async fn link_request(&self, phone: &str, body: Value) -> Value {
        let Ok(backend) = self.computer_backend() else {
            return json!({"version": 1, "kind": "computerReply", "result":
                refused("unavailable", "This computer cannot take requests now.")});
        };
        let request_hash = hash(&serde_json::to_vec(&body).unwrap_or_default());
        let Ok(body) = serde_json::from_value::<Body>(body) else {
            return json!({"version": 1, "kind": "computerReply", "result":
                refused("invalid_request", "The request could not be read.")});
        };
        let outcome = self.link_outcome(&backend, phone, &body, &request_hash).await;
        let runner = bounded(backend.link_device()).await.unwrap_or_default();
        json!({
            "version": 1, "kind": "computerReply", "scope": body.scope, "computerId": body.computer_id,
            "requestId": body.id, "requestHash": request_hash, "runnerDeviceId": runner,
            "recipientDeviceId": phone, "result": outcome,
        })
    }

    async fn link_outcome(
        &self,
        backend: &Arc<dyn crate::session_sync::Backend>,
        phone: &str,
        body: &Body,
        request_hash: &str,
    ) -> Outcome {
        let wb = self.workbench();
        let identity = backend.identity().clone();
        let Ok(info) = self.computer_info().await else {
            return refused("unavailable", "This computer cannot take requests now.");
        };
        let runner = bounded(backend.link_device()).await.ok();
        let scope = backend.link_access().map(|access| Scope {
            gateway: access.gateway,
            tenant_id: access.tenant_id,
            person_id: access.person_id,
        });
        let now = backend.control_now();
        let uuid = |value: &str| uuid::Uuid::try_parse(value).is_ok_and(|id| id.hyphenated().to_string() == value);
        let ttl = body.expires_at.saturating_sub(body.issued_at);
        if body.version != 1
            || body.kind != "computerRequest"
            || Some(&body.scope) != scope.as_ref()
            || body.computer_id != info.computer_id
            || Some(&body.runner_device_id) != runner.as_ref()
            || body.sender_device_id != phone
            || !uuid(&body.id)
            || body.expires_at <= now
            || ttl <= 0
            || ttl > body.operation.admission_ms()
            || body.issued_at > now + 5_000
            || !body.operation.valid()
        {
            return refused(
                "invalid_request",
                "The request does not fit this computer. Refresh and try again.",
            );
        }
        if body.generation != info.generation {
            return refused("unavailable", "This computer changed. Refresh and try again.");
        }
        let target = RequestTarget {
            id: body.id.clone(),
            hash: request_hash.to_string(),
            sender: phone.to_string(),
            computer_id: body.computer_id.clone(),
            generation: body.generation,
            expires_at: body.expires_at,
            creation_hash: None,
        };
        let reserved = wb.store().computer_reserve(&identity.scope, &identity.user, &target);
        match reserved {
            Ok(true) => {}
            // A request seen before never runs again: only a provable session or none.
            Ok(false) => {
                let stored = wb.store().computer_request(&identity.scope, &identity.user, &target.id);
                return match stored {
                    Ok(Some(stored)) if stored.sender == phone => self.recovered_computer_result(&stored),
                    _ => Outcome::Uncertain { thread_id: None },
                };
            }
            Err(_) => return refused("unavailable", "This computer cannot take requests now."),
        }
        let staged = wb
            .store()
            .computer_stage(&identity.scope, &identity.user, &target, "executing");
        if staged.is_err() {
            return Outcome::Uncertain { thread_id: None };
        }
        let request = Request {
            target: target.clone(),
            operation: body.operation.clone(),
        };
        let outcome = self.answer_request(backend, &info, request).await;
        // Its reply goes on the link: nothing waits for the mailbox.
        let _ = wb.store().computer_ack(&identity.scope, &identity.user, &target.id);
        outcome
    }
}
