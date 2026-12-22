use serde_json::json;

use super::*;
use crate::bot_sessions::{read_card, read_detail};

#[test]
fn a_card_from_a_gateway_without_the_conversation_has_no_turn() {
    let card = read_card(&json!({
        "id": "brun_1", "botId": "bot_1", "status": "done", "queuedAt": "2026-12-21T09:00:00Z", "message": "hi"
    }))
    .expect("a card");
    assert_eq!(card.turn, None);
    let detail = read_detail(&json!({ "session": { "id": "bss_1" }, "runs": [] }));
    assert_eq!(detail.session.conversation, None);
}

#[test]
fn a_turn_reads_what_it_knows_and_keeps_the_rest_out() {
    let card = read_card(&json!({
        "id": "brun_2", "botId": "bot_1", "status": "running", "queuedAt": "2026-12-21T10:42:00Z",
        "turn": {
            "kind": "event", "sessionId": "cs_c1", "generation": 2, "startEvent": 41, "state": "accepted",
            "members": [
                { "runId": "brun_2", "eventId": "gh_1", "event": { "source": "github", "title": "PR #2241 opened" } },
                "not an object",
                { "runId": "brun_3", "event": 7 }
            ],
            "posted": [{ "source": "slack", "target": "#nexus-bots" }],
            "worker": { "sessionId": "cs_w1", "title": null }
        }
    }))
    .expect("a card");
    let turn = card.turn.expect("a turn");
    assert_eq!(turn.kind, TurnKind::Event);
    assert_eq!((turn.start_event, turn.end_event), (Some(41), None));
    assert!(turn.state.stoppable());
    assert_eq!(turn.members.len(), 2, "a member that is not an object is dropped");
    assert_eq!(
        turn.members[0].event.as_ref().map(|event| event.source.as_str()),
        Some("github")
    );
    assert_eq!(
        turn.members[1].event, None,
        "an event that does not read is left out, its member kept"
    );
    assert_eq!(turn.posted[0].target, "#nexus-bots");
    assert_eq!(
        turn.worker, None,
        "a worker without the turn that started it does not read"
    );
}

#[test]
fn a_kind_or_state_this_client_does_not_know_reads_as_unknown() {
    let card = read_card(&json!({
        "id": "brun_4", "botId": "bot_1", "status": "done", "queuedAt": "2026-12-21T11:00:00Z",
        "turn": { "kind": "telepathy", "state": "levitating", "generation": 3 }
    }))
    .expect("the card still reads");
    let turn = card.turn.expect("a turn");
    assert_eq!((turn.kind, turn.state), (TurnKind::Unknown, TurnState::Unknown));
    assert!(!turn.state.stoppable());
}

#[test]
fn a_per_run_card_is_no_turn_and_keeps_why_it_ran_on_its_own() {
    // As Gateway sends a run of a conversation bot that runs on its own session.
    let per_run = |reason: Value| {
        read_card(&json!({
            "id": "brun_5", "botId": "bot_1", "status": "queued", "queuedAt": "2026-12-21T12:00:00Z",
            "turn": { "state": "per_run", "group": "brun_5", "legacyReason": reason }
        }))
        .expect("a card")
    };
    let card = per_run(json!("image"));
    assert_eq!(card.turn, None, "a per-run card is not a turn of the conversation");
    assert_eq!(card.legacy_reason, Some(LegacyReason::Image));
    assert_eq!(
        per_run(json!("generation_churn")).legacy_reason,
        Some(LegacyReason::GenerationChurn)
    );
    assert_eq!(per_run(json!("something_new")).legacy_reason, Some(LegacyReason::Other));
    assert_eq!(
        per_run(Value::Null).legacy_reason,
        Some(LegacyReason::Other),
        "a per-run card without a reason"
    );

    let turn = read_card(&json!({
        "id": "brun_6", "botId": "bot_1", "status": "queued", "queuedAt": "2026-12-21T12:01:00Z",
        "turn": { "state": "queued", "group": "brun_6" }
    }))
    .expect("a card");
    assert_eq!((turn.turn.is_some(), turn.legacy_reason), (true, None));
}

#[test]
fn a_bot_session_carries_its_conversation() {
    let detail = read_detail(&json!({
        "session": { "id": "bss_1", "conversation": { "sessionId": "cs_c2", "generation": 2, "needsSignIn": true } },
        "runs": []
    }));
    let conversation = detail.session.conversation.expect("a conversation");
    assert_eq!(conversation.session_id.as_deref(), Some("cs_c2"));
    assert!(conversation.needs_sign_in);
    assert!(!conversation.enrolled, "left out reads as not enrolled");
}

#[test]
fn sign_ins_keep_only_what_this_client_can_sign_in() {
    let read = read_sign_ins(&json!({
        "signIns": [
            { "kind": "generation", "botId": "bot_1", "generation": 1, "accountId": "c_0" },
            { "kind": "worker", "botId": "bot_1", "workerSessionId": "cs_w", "machineId": "cm_w", "accountId": "c_0" },
            { "kind": "future", "botId": "bot_1" },
            { "kind": "generation" }
        ],
        "legacyWaiting": true
    }));
    let kinds: Vec<SignInKind> = read.sign_ins.iter().map(|entry| entry.kind).collect();
    assert_eq!(kinds, [SignInKind::Generation, SignInKind::Worker]);
    assert!(read.legacy_waiting);
    assert!(
        !read_sign_ins(&json!({ "signIns": [] })).legacy_waiting,
        "left out: nothing to claim"
    );
}

#[test]
fn served_only_when_the_account_says_true() {
    assert!(served(&json!({ "features": { "botConversation": true } })));
    assert!(!served(&json!({ "features": { "botConversation": "true" } })));
    assert!(!served(&json!({ "features": { "bots": true } })));
}

#[test]
fn a_sign_in_answer_without_a_machine_does_not_read() {
    assert_eq!(
        read_sign_in(&json!({ "generation": 1, "machineId": "cm_1", "accountId": "c_0" })).map(|a| a.generation),
        Some(1)
    );
    assert_eq!(
        read_sign_in(&json!({ "generation": 1, "machineId": "", "accountId": "c_0" })),
        None
    );
}
