use nexus_client::bot_sessions::BotSession;
use nexus_client::bots::Bot;
use serde_json::{Value, json};

use super::conversation;

fn bot(fields: Value) -> Bot {
    let mut wire = json!({
        "id": "bot_a", "kind": "custom", "name": "Triage", "job": "j", "ownerKind": "person", "agent": "claude",
        "runsOn": "cloud", "audience": "projects", "trust": "ask_first",
        "limits": {"runsPerHour": 20, "maxWorkers": 2}, "grants": {"merge": false, "deploy": false},
        "paused": false, "skippedCount": 0, "createdAt": "t", "updatedAt": "t"
    });
    for (key, value) in fields.as_object().expect("fields") {
        wire[key] = value.clone();
    }
    serde_json::from_value(wire).expect("bot wire fixture")
}

fn session(conversation: Value) -> BotSession {
    serde_json::from_value(json!({"id": "bs_1", "botId": "bot_a", "conversation": conversation}))
        .expect("session wire fixture")
}

#[test]
fn a_bot_talks_as_one_conversation_only_where_gateway_serves_it() {
    let credits = bot(json!({"pays": "credits"}));
    assert!(conversation(true, &credits, None));
    assert!(!conversation(false, &credits, None), "not served: today's chat");
    assert!(!conversation(true, &bot(json!({"kind": "nexus"})), None));
    assert!(!conversation(true, &bot(json!({"runsOn": "byoc"})), None));
    // A company bot talks as one conversation whatever pays for it.
    assert!(conversation(
        true,
        &bot(json!({"ownerKind": "company", "pays": "api_key"})),
        None
    ));
    // Gateway keeps a run per message for a personal bot on its own API key, or one that names no payer.
    assert!(!conversation(true, &bot(json!({"pays": "api_key"})), None));
    assert!(!conversation(true, &bot(json!({})), None));
}

#[test]
fn a_plan_bot_talks_as_one_conversation_once_its_machine_was_signed_in() {
    let plan = bot(json!({"pays": "plan"}));
    assert!(!conversation(true, &plan, None), "its session is not read yet");
    let old_gateway: BotSession =
        serde_json::from_value(json!({"id": "bs_1", "botId": "bot_a"})).expect("session wire fixture");
    assert!(!conversation(true, &plan, Some(&old_gateway)));
    let waiting = session(json!({"generation": 0, "needsSignIn": true, "enrolled": false}));
    assert!(
        !conversation(true, &plan, Some(&waiting)),
        "never signed in: each message starts a run"
    );
    // Enrolled, and a new machine waits for its sign-in: the bot still talks as one conversation.
    let renewing = session(json!({"generation": 2, "needsSignIn": true, "enrolled": true}));
    assert!(conversation(true, &plan, Some(&renewing)));
    assert!(!conversation(false, &plan, Some(&renewing)));
}
