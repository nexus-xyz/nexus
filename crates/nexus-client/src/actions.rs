//! Gateway's agent action relay: the routes a cloud session or a bot run uses to act on the person's Nexus app, and
//! the computer inbox an engine reads to run what Gateway queued for its local sessions. Each path is named once here.

use serde_json::Value;

use crate::url::enc;

/// Whether Gateway relays agent actions, by the account answer (`GET /v1/tenants/me`): `features.actionRelay` is
/// `true`. Left out (off, or a Gateway older than it), no.
pub fn served(account: &Value) -> bool {
    account.pointer("/features/actionRelay").and_then(Value::as_bool) == Some(true)
}

/// `GET`: `{ actor, actions: [{ id, class, tier, summary, args, granted, reason?, message? }] }`.
pub const CATALOG: &str = "/v1/actions/catalog";

/// `POST { action, target, args, computerId? }`: `{ id, status, result?, reason?, message? }`.
pub const ACTIONS: &str = "/v1/actions";

/// `GET`: one action request, as [`ACTIONS`] answers it, with `action`, `targets`, `actor` and `createdAt`.
pub fn action(id: &str) -> String {
    format!("{ACTIONS}/{}", enc(id))
}

/// `GET ?wait=<seconds>`: the items Gateway queued for computer `id`, oldest first. It waits up to `wait` seconds
/// for one to come.
pub fn inbox(id: &str, wait_secs: u64) -> String {
    format!("{}/{}/inbox?wait={wait_secs}", crate::computers::LIST, enc(id))
}

/// `POST { result }`: confirms inbox item `item` of computer `id`, with what running it did.
pub fn inbox_ack(id: &str, item: &str) -> String {
    format!("{}/{}/inbox/{}/ack", crate::computers::LIST, enc(id), enc(item))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn served_only_when_the_account_says_true() {
        assert!(served(&json!({"features": {"actionRelay": true}})));
        assert!(!served(&json!({"features": {"actionRelay": false}})));
        assert!(!served(&json!({"features": {"botSetup": true}})));
        assert!(!served(&json!({})));
    }

    #[test]
    fn ids_in_a_path_are_escaped() {
        assert_eq!(action("act_1"), "/v1/actions/act_1");
        assert_eq!(inbox("c/1", 25), "/v1/computers/c%2F1/inbox?wait=25");
        assert_eq!(inbox_ack("c1", "it 1"), "/v1/computers/c1/inbox/it%201/ack");
    }
}
