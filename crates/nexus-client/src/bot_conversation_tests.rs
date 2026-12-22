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
    // Gateway's answer as its serializer writes it: the list is `entries`, a field it has no value for is null or left
    // out, and each entry says whether its bot is enrolled.
    let read = read_sign_ins(&json!({
        "entries": [
            { "kind": "generation", "botId": "bot_1", "machineId": null, "accountId": null, "enrolled": false },
            {
                "kind": "generation", "botId": "bot_2", "generation": 2, "machineId": "cm_g2", "accountId": "acct_1",
                "enrolled": true
            },
            {
                "kind": "worker", "botId": "bot_1", "workerSessionId": "cs_w", "machineId": "cm_w", "accountId": "c_0",
                "enrolled": true
            },
            { "kind": "future", "botId": "bot_1", "machineId": null, "accountId": null, "enrolled": true },
            { "kind": "generation", "machineId": null, "accountId": null, "enrolled": true }
        ],
        "legacyWaiting": true
    }));
    let kinds: Vec<SignInKind> = read.sign_ins.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [SignInKind::Generation, SignInKind::Generation, SignInKind::Worker]
    );
    assert_eq!(read.sign_ins[1].generation, Some(2));
    assert_eq!(read.sign_ins[1].machine_id.as_deref(), Some("cm_g2"));
    assert_eq!(read.sign_ins[2].worker_session_id.as_deref(), Some("cs_w"));
    assert!(read.legacy_waiting);
    assert!(
        !read_sign_ins(&json!({ "entries": [] })).legacy_waiting,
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

/// Gateway's sign-in list as the shared fixture has it. Gateway's own test checks that it serializes exactly this.
#[test]
fn the_sign_ins_fixture_reads_whole() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/bot_conversation/plan_sign_ins.json")).expect("JSON");
    let read = read_sign_ins(&fixture);
    let kinds: Vec<SignInKind> = read.sign_ins.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [SignInKind::Generation, SignInKind::Generation, SignInKind::Worker]
    );
    assert_eq!(read.sign_ins[0].machine_id, None, "a conversation not reserved yet");
    assert_eq!(read.sign_ins[1].generation, Some(2));
    assert_eq!(read.sign_ins[1].machine_id.as_deref(), Some("cm_triage_2"));
    assert_eq!(read.sign_ins[1].account_id.as_deref(), Some("acct_claude_main"));
    assert_eq!(read.sign_ins[2].worker_session_id.as_deref(), Some("cs_worker_2"));
    assert_eq!(read.sign_ins[2].machine_id.as_deref(), Some("cm_worker_2"));
    assert!(read.legacy_waiting);
}
