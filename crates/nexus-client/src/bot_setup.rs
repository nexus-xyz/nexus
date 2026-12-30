//! Gateway's routes for a bot's setup by talking to it: what it does, where it works and what wakes it. The bot reads
//! its setup, previews and proposes a change from its own run, and proposes a new bot; only its owner accepts a
//! proposal, in the app, unless the organization lets safe changes apply at once.

use serde_json::Value;

/// The header that names the local bot run a setup call comes from, beside [`RUN_TOKEN_HEADER`]. Gateway takes a local
/// run's setup call on the owner's own sign-in only with both.
pub const RUN_HEADER: &str = "x-nexus-bot-run";
/// The header that carries the local run's lease token, from its claim. Never log its value.
pub const RUN_TOKEN_HEADER: &str = "x-nexus-bot-run-token";

/// Whether Gateway serves it, by the account answer (`GET /v1/tenants/me`): `features.botSetup` is `true`. Left out
/// (off, or a Gateway older than it), no.
pub fn served(account: &Value) -> bool {
    account.pointer("/features/botSetup").and_then(Value::as_bool) == Some(true)
}

/// `GET`: `{ botId, instructions, projects, triggers, availableProjects, proposals, selfSetup }`, where `selfSetup` is
/// `off`, `propose` or `apply_safe`.
pub fn setup(bot_id: &str) -> String {
    format!("{}/setup", crate::bots::one(bot_id))
}

/// `POST { instructions?, projects?, addTriggers?, removeTriggers?, connect? }`: 201 with the proposal. Its `state` is
/// `open`, and it changes nothing until the owner accepts it; or `applied` with `undoUntil` (epoch milliseconds), when
/// the organization lets a safe change apply at once.
pub fn proposals(bot_id: &str) -> String {
    format!("{}/proposals", setup(bot_id))
}

/// `POST` the same body as [`proposals`]: 200 `{ triggers: [{ index, kind, timezone?, nextRuns?, events?, reason? }],
/// at }`, times in epoch milliseconds. `nextRuns` holds a time trigger's next runs; `events` an event trigger's recent
/// matches (`{ at, summary }`), and `reason` (`no_recent_events` or `events_not_kept`) says why there are none. It
/// changes nothing.
pub fn preview(bot_id: &str) -> String {
    format!("{}/preview", setup(bot_id))
}

/// `POST { name, job, projects?, triggers?, runtime?: { agent?, runsOn? } }`: 201 with the new bot proposal `{ id,
/// state, name, job, projects, triggers, runtime, fromBotId, runId, createdAt, settledAt, botId }`. `state` is `open`,
/// `accepted`, `rejected` or `replaced`; times are epoch milliseconds, and `botId` is null until the owner accepts it.
/// No bot exists before that.
pub fn new_bot_proposals() -> String {
    format!("{}/proposals", crate::bots::BOTS)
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

    #[test]
    fn the_routes_name_the_bot_and_a_new_bot_has_none() {
        assert_eq!(setup("bot_1"), "/v1/bots/bot_1/setup");
        assert_eq!(proposals("bot_1"), "/v1/bots/bot_1/setup/proposals");
        assert_eq!(preview("bot_1"), "/v1/bots/bot_1/setup/preview");
        assert_eq!(new_bot_proposals(), "/v1/bots/proposals");
    }
}
