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
fn a_conversation_field_that_does_not_read_drops_only_itself() {
    let session = crate::bot_sessions::read_session(&json!({
        "id": "bss_1",
        "conversation": { "sessionId": 9, "generation": "two", "startedAt": "2026-12-21", "needsSignIn": true, "enrolled": true }
    }))
    .expect("a session");
    let conversation = session.conversation.expect("the conversation still reads");
    assert!(conversation.needs_sign_in);
    assert!(conversation.enrolled);
    assert_eq!(
        (
            conversation.session_id,
            conversation.generation,
            conversation.started_at
        ),
        (None, 0, None)
    );
}

/// Gateway's answers, as its serializer writes them. Gateway's own tests check that it writes exactly these files.
fn fixture(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/fixtures/bot_conversation/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).expect("the fixture")).expect("the fixture is JSON")
}

#[test]
fn gateways_bot_session_reads_with_its_conversation() {
    let session = crate::bot_sessions::read_session(&fixture("bot_session.json")).expect("a session");
    assert_eq!(
        session.conversation,
        Some(Conversation {
            session_id: Some("cs_conv_4".into()),
            generation: 4,
            started_at: Some(1_799_050_000_000),
            needs_sign_in: true,
            enrolled: true,
        })
    );
}

#[test]
fn gateways_account_features_turn_the_conversation_on() {
    assert!(served(&fixture("tenants_me_features.json")));
}

#[test]
fn gateways_event_turn_reads_whole() {
    let card = read_card(&fixture("run_card_turn.json")).expect("a card");
    let turn = card.turn.expect("a turn");
    assert_eq!(
        (turn.kind, turn.state, turn.generation),
        (TurnKind::Event, TurnState::Accepted, 4)
    );
    assert_eq!((turn.start_event, turn.end_event), (Some(41), None));
    let titles: Vec<_> = turn
        .members
        .iter()
        .map(|member| member.event.as_ref().and_then(|event| event.title.as_deref()))
        .collect();
    assert_eq!(titles, [Some("PR #2241 opened"), Some("PR #2241 synchronized")]);
    assert_eq!(
        turn.members[0].event.as_ref().and_then(|event| event.kind.as_deref()),
        Some("pull_request.opened")
    );
    assert_eq!(turn.posted[0].delivered_at.as_deref(), Some("2026-12-21T10:43:10Z"));
    assert_eq!(card.sessions[1].role, crate::bot_sessions::CardRole::Worker);
    assert!(!turn.quiet && !turn.skipped && turn.worker.is_none());
}

#[test]
fn gateways_quiet_turn_reads_with_its_reason() {
    let turn = read_card(&fixture("run_card_quiet.json"))
        .and_then(|card| card.turn)
        .expect("a turn");
    assert!(turn.quiet);
    assert_eq!(
        turn.quiet_reason.as_deref(),
        Some("Nothing to do: CI is still running.")
    );
    assert_eq!((turn.start_event, turn.end_event), (Some(52), Some(58)));
    assert!(turn.posted.is_empty());
}

#[test]
fn gateways_per_run_card_is_no_turn_and_keeps_its_reason() {
    let card = read_card(&fixture("run_card_per_run.json")).expect("a card");
    assert_eq!(card.turn, None);
    assert_eq!(card.legacy_reason, Some(LegacyReason::Image));
    assert_eq!(card.message.as_deref(), Some("What is in this screenshot?"));
    // Gateway writes a person's message in a bot session as `manual`.
    assert_eq!(card.source, Some(crate::bot_sessions::RunSource::Manual));
    assert!(card.sessions.is_empty());
}

#[test]
fn gateways_worker_end_turn_reads_with_the_turn_that_started_the_worker() {
    let card = read_card(&fixture("run_card_worker_end.json")).expect("a card");
    let turn = card.turn.expect("a turn");
    assert_eq!(turn.kind, TurnKind::WorkerEnd);
    assert_eq!(
        turn.worker,
        Some(TurnWorker {
            session_id: "cs_worker_2".into(),
            origin_run: "brun_7".into(),
            title: Some("Fix CI on #2241".into()),
        })
    );
    assert_eq!(turn.members[0].run_id.as_deref(), Some("brun_11"));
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
