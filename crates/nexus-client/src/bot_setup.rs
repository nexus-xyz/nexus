//! Gateway's routes for a bot's setup by talking to it: what it does, where it works and what wakes it. The bot reads
//! its setup and proposes a change from its own run; only its owner accepts one, in the app.

use serde_json::Value;

/// Whether Gateway serves it, by the account answer (`GET /v1/tenants/me`): `features.botSetup` is `true`. Left out
/// (off, or a Gateway older than it), no.
pub fn served(account: &Value) -> bool {
    account.pointer("/features/botSetup").and_then(Value::as_bool) == Some(true)
}

/// `GET`: `{ instructions, projects, triggers, availableProjects?, proposals }`.
pub fn setup(bot_id: &str) -> String {
    format!("{}/setup", crate::bots::one(bot_id))
}

/// `POST { instructions?, projects?, addTriggers?, removeTriggers?, connect? }`: 201 with the proposal. It changes
/// nothing until the owner accepts it.
pub fn proposals(bot_id: &str) -> String {
    format!("{}/proposals", setup(bot_id))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn served_only_when_the_account_says_true() {
        assert!(served(&json!({"features": {"botSetup": true}})));
        assert!(!served(&json!({"features": {"botSetup": false}})));
        assert!(!served(&json!({"features": {"botMemory": true}})));
    }
}
