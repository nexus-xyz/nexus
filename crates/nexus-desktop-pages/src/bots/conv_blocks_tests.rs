use nexus_client::bot_sessions::{RunCard, read_card};
use nexus_desktop_models::bots::runs::{RunEvent, RunLog};
use nexus_desktop_models::code_blocks::Block;
use nexus_workbench::event::WbEvent;
use serde_json::{Value, json};

use super::{Head, blocks};
use crate::bots::run_blocks::{TRIGGERED, chat_blocks};

/// A card, newest first as Gateway answers, with `turn` when it is a conversation's turn.
fn card(id: &str, at: &str, message: Option<&str>, turn: Option<Value>, sessions: Value) -> RunCard {
    read_card(&json!({
        "id": id, "botId": "bot_a", "status": "done", "queuedAt": format!("2026-12-12T{at}:00Z"), "message": message,
        "botSessionId": "bss_1", "sessions": sessions, "turn": turn
    }))
    .expect("a card")
}

/// A schedule's turn the bot ended with nothing to say.
fn quiet(id: &str, at: &str, source: &str) -> RunCard {
    let turn = json!({
        "kind": "event", "generation": 1, "state": "done", "quiet": true, "quietReason": "Nothing new.",
        "members": [{ "eventId": format!("ev_{id}"), "event": { "source": source, "kind": "tick", "title": "Check" } }]
    });
    card(id, at, None, Some(turn), json!([]))
}

fn heads(chat: &crate::bots::run_blocks::ChatBlocks) -> Vec<String> {
    chat.heads
        .iter()
        .map(|(_, head)| match head {
            Head::Event(event) => format!("event {}", event.run),
            Head::Fold(fold) => format!("fold {} of {}", fold.key, fold.count),
            Head::Worker(worker) => format!("worker {} done {}", worker.session, worker.done),
            Head::Divider(run) => format!("divider {run}"),
        })
        .collect()
}

#[test]
fn a_new_generation_opens_under_a_divider_and_its_quiet_turns_never_fold_with_the_last() {
    let fresh = |id: &str, at: &str| {
        let mut card = quiet(id, at, "time");
        card.turn.as_mut().expect("a turn").generation = 2;
        card
    };
    let cards = vec![
        fresh("brun_4", "12:00"),
        fresh("brun_3", "11:00"),
        quiet("brun_2", "10:00", "time"),
        quiet("brun_1", "09:00", "time"),
    ];
    assert_eq!(
        heads(&draw(&cards, true, &[])),
        ["fold brun_1 of 2", "divider brun_3", "fold brun_3 of 2"],
        "the divider sits between the generations, and none sits above the first"
    );
}

fn draw(cards: &[RunCard], conversation: bool, open: &[&str]) -> crate::bots::run_blocks::ChatBlocks {
    blocks(
        conversation,
        cards,
        0,
        |_| true,
        |_| &RunLog::Unread,
        |_| &[] as &[RunEvent],
        |key| open.contains(&key),
    )
}

#[test]
fn quiet_turns_of_one_trigger_in_a_row_fold_into_one_counted_row_that_opens_in_place() {
    // Newest first: an hourly check thrice, a quiet GitHub event between, then once more.
    let cards = vec![
        quiet("brun_6", "14:00", "time"),
        quiet("brun_5", "13:00", "time"),
        quiet("brun_4", "12:00", "github"),
        quiet("brun_3", "11:00", "time"),
        quiet("brun_2", "10:00", "time"),
        quiet("brun_1", "09:00", "time"),
    ];
    let chat = draw(&cards, true, &[]);
    assert_eq!(
        heads(&chat),
        ["fold brun_1 of 3", "event brun_4", "fold brun_5 of 2"],
        "a fold counts the quiet turns of one trigger in a row; another trigger's ends it"
    );
    assert_eq!(chat.blocks.len(), 3, "a folded turn has no rows of its own");
    let single = chat
        .segments
        .iter()
        .find(|segment| segment.run == "brun_4")
        .expect("its turn");
    assert_eq!(
        single.quiet.as_deref(),
        Some("Nothing new."),
        "a quiet event keeps its faint line"
    );

    let open = draw(&cards, true, &["brun_1"]);
    assert_eq!(
        heads(&open)[..4],
        ["fold brun_1 of 3", "event brun_1", "event brun_2", "event brun_3"],
        "an open fold shows each event under it"
    );
}

#[test]
fn a_turn_a_person_started_never_folds_and_one_quiet_turn_is_its_own_event() {
    let mine = json!({ "kind": "message", "generation": 1, "state": "done", "quiet": true });
    let cards = vec![
        quiet("brun_3", "11:00", "time"),
        card("brun_2", "10:00", Some("anything new?"), Some(mine), json!([])),
        quiet("brun_1", "09:00", "time"),
    ];
    let chat = draw(&cards, true, &[]);
    assert_eq!(heads(&chat), ["event brun_1", "event brun_3"]);
    let message = chat
        .segments
        .iter()
        .find(|segment| segment.run == "brun_2")
        .expect("the message");
    assert_eq!(message.quiet, None, "the bot always answers a person");
    assert!(
        matches!(chat.blocks[1], Block::User { .. }),
        "a person's message is theirs, as a bubble"
    );
}

#[test]
fn without_the_conversation_the_chat_is_drawn_run_by_run_as_before() {
    let cards = vec![
        quiet("brun_2", "10:00", "time"),
        card("brun_1", "09:00", Some("hi"), None, json!([])),
    ];
    let off = draw(&cards, false, &[]);
    assert_eq!(off, chat_blocks(&cards, 0, |_| true, |_| &RunLog::Unread));
    assert!(off.heads.is_empty(), "no event rows");
    assert!(
        off.blocks
            .iter()
            .any(|block| matches!(block, Block::Notice(text) if text == TRIGGERED)),
        "a trigger's run keeps its notice"
    );

    let on = draw(&cards, true, &[]);
    assert!(
        !on.blocks
            .iter()
            .any(|block| matches!(block, Block::Notice(text) if text == TRIGGERED)),
        "an event is the bot's, not a bubble on the person's side"
    );
    assert_eq!(
        on.blocks[0], off.blocks[0],
        "a run from before the conversation draws as it did"
    );
}

#[test]
fn a_worker_card_sits_under_the_turn_that_started_it_and_settles_when_its_end_comes() {
    let started = json!({ "kind": "event", "generation": 1, "state": "done",
        "members": [{ "event": { "source": "github", "kind": "pull_request.opened", "title": "PR #2241" } }] });
    let worker = json!([{ "id": "cs_w", "role": "worker" }]);
    let origin = card("brun_1", "10:00", None, Some(started), worker);
    let live = draw(std::slice::from_ref(&origin), true, &[]);
    assert_eq!(heads(&live), ["event brun_1", "worker cs_w done false"]);

    let ended = json!({ "kind": "worker_end", "generation": 1, "state": "done",
        "worker": { "sessionId": "cs_w", "originRun": "brun_1", "title": "Check #2241" } });
    let end = card("brun_2", "10:30", None, Some(ended), json!([]));
    let cards = vec![end.clone(), origin];
    let done = draw(&cards, true, &[]);
    assert_eq!(
        heads(&done),
        ["event brun_1", "worker cs_w done true"],
        "one card, now its result"
    );
    let Some(Head::Worker(card)) = done.heads.last().map(|(_, head)| head) else {
        panic!("a worker card");
    };
    assert_eq!(card.title.as_deref(), Some("Check #2241"));

    assert_eq!(card.result, None, "its end was not read yet");

    // The turn that started it is out of the chat: the end shows its own card.
    let alone = draw(std::slice::from_ref(&end), true, &[]);
    assert_eq!(heads(&alone), ["worker cs_w done true"]);
}

#[test]
fn only_a_workers_own_end_settles_its_card() {
    // A turn that is no worker's end but names a worker, as a later Gateway might.
    let started = json!({ "kind": "event", "generation": 1, "state": "done",
        "worker": { "sessionId": "cs_w", "originRun": "brun_1" } });
    let origin = card(
        "brun_1",
        "10:00",
        None,
        Some(started),
        json!([{ "id": "cs_w", "role": "worker" }]),
    );
    let chat = draw(std::slice::from_ref(&origin), true, &[]);
    assert_eq!(heads(&chat), ["event brun_1", "worker cs_w done false"]);
}

#[test]
fn a_finished_worker_card_says_the_first_line_of_what_the_bot_said_of_its_end() {
    let started = json!({ "kind": "event", "generation": 1, "state": "done" });
    let origin = card(
        "brun_1",
        "10:00",
        None,
        Some(started),
        json!([{ "id": "cs_w", "role": "worker" }]),
    );
    let ended = json!({ "kind": "worker_end", "generation": 1, "state": "done",
        "worker": { "sessionId": "cs_w", "originRun": "brun_1" } });
    let end = card("brun_2", "10:30", None, Some(ended), json!([]));
    let text = |seq, text: &str, parent: Option<&str>| -> RunEvent {
        let event = WbEvent::Text {
            id: format!("t{seq}"),
            text: text.into(),
            parent: parent.map(str::to_string),
        };
        (seq, seq, Some(event))
    };
    let said = vec![
        text(1, "a sub-agent's note", Some("task_1")),
        text(
            2,
            "\nOUTCOME: checked CI on #2241\nPR #2241 is green.\nDetails follow.",
            None,
        ),
    ];
    let chat = blocks(
        true,
        &[end, origin],
        0,
        |_| true,
        |_| &RunLog::Unread,
        |card| match card.run.id.as_str() {
            "brun_2" => said.as_slice(),
            _ => &[] as &[RunEvent],
        },
        |_| false,
    );
    let Some(Head::Worker(card)) = chat.heads.last().map(|(_, head)| head) else {
        panic!("a worker card");
    };
    assert_eq!(card.result.as_deref(), Some("PR #2241 is green."));
}

#[test]
fn a_turn_shows_only_its_own_events_and_its_slack_answer_says_where_else_it_went() {
    let turn = json!({ "kind": "event", "generation": 1, "state": "done", "startEvent": 4, "endEvent": 5,
        "members": [{ "event": { "source": "slack", "title": "Ana: is the summary out?" } }],
        "posted": [{ "source": "slack", "target": "#nexus-bots" }] });
    let cards = vec![card("brun_1", "09:14", None, Some(turn), json!([]))];
    let events: Vec<RunEvent> = vec![
        (
            4,
            0,
            Some(WbEvent::User {
                text: "prompt".into(),
                images: Vec::new(),
                from: None,
                inbox_ids: Vec::new(),
            }),
        ),
        (
            5,
            1,
            Some(WbEvent::Text {
                id: "a".into(),
                text: "Yes, at 9:02.".into(),
                parent: None,
            }),
        ),
    ];
    let chat = blocks(
        true,
        &cards,
        0,
        |_| true,
        |_| &RunLog::Unread,
        |_| events.as_slice(),
        |_| false,
    );
    assert_eq!(
        chat.blocks.len(),
        2,
        "the event, then the answer: the prompt is the event"
    );
    assert!(matches!(&chat.blocks[1], Block::Text(text) if text == "Yes, at 9:02."));
    assert_eq!(chat.segments[0].posted, ["#nexus-bots"]);
}

#[test]
fn a_skipped_event_keeps_its_row_and_a_faint_skipped_line_and_never_folds_with_quiet_ones() {
    let turn = json!({
        "kind": "event", "generation": 1, "state": "cancelled", "skipped": true,
        "members": [{ "eventId": "ev_s", "event": { "source": "time", "kind": "tick", "title": "Check" } }]
    });
    let cards = vec![
        quiet("brun_3", "11:00", "time"),
        card("brun_2", "10:00", None, Some(turn), json!([])),
        quiet("brun_1", "09:00", "time"),
    ];
    let chat = draw(&cards, true, &[]);
    assert_eq!(heads(&chat), ["event brun_1", "event brun_2", "event brun_3"]);
    let skipped = chat
        .segments
        .iter()
        .find(|segment| segment.run == "brun_2")
        .expect("its segment");
    assert_eq!(skipped.quiet.as_deref(), Some(super::SKIPPED));
}

#[test]
fn a_run_that_left_the_conversation_draws_on_its_own_and_says_why() {
    use nexus_client::bot_conversation::LegacyReason;
    let legacy = |id: &str, at: &str, reason: &str| {
        read_card(&json!({
            "id": id, "botId": "bot_a", "status": "done", "queuedAt": format!("2026-12-12T{at}:00Z"), "message": "hi",
            "botSessionId": "bss_1", "sessions": [], "turn": { "state": "per_run", "legacyReason": reason }
        }))
        .expect("a card")
    };
    // Newest first: a reason this app does not know yet, a churn fallback, then a turn of the conversation.
    let cards = vec![
        legacy("brun_3", "11:00", "something_new"),
        legacy("brun_2", "10:00", "generation_churn"),
        quiet("brun_1", "09:00", "time"),
    ];
    let chat = draw(&cards, true, &[]);
    let reasons: Vec<Option<LegacyReason>> = chat.segments.iter().map(|segment| segment.legacy).collect();
    assert_eq!(
        reasons,
        [None, Some(LegacyReason::GenerationChurn), Some(LegacyReason::Other)]
    );
    assert_eq!(
        heads(&chat),
        ["event brun_1"],
        "the fallback runs draw as runs, not as turns"
    );
}
