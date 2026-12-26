//! A relayed call that answers cards ("Answer cards by voice" on): the read-back, the clear verb, the one re-ask, the
//! binding to the card's request id, and the tiers. The commands stand in for the voice and the session.

use serde_json::json;

use super::*;
use crate::cards::{self, Card, CardAnswer};

const T0: i64 = 1_000;

fn bash(request_id: &str, command: &str) -> Card {
    Card {
        request_id: request_id.into(),
        tool: "Bash".into(),
        summary: command.into(),
        input: json!({ "command": command }),
        review: Default::default(),
    }
}

fn question(request_id: &str, text: &str) -> Card {
    Card {
        request_id: request_id.into(),
        tool: "AskUserQuestion".into(),
        summary: text.into(),
        input: json!({ "questions": [{ "question": text }] }),
        review: Default::default(),
    }
}

/// A relayed call, cards on unless `off`, that asked turn 1 and waits while the agent works.
fn asked(on: bool) -> Call {
    let mut call = Call::relayed(T0);
    call.set_answers_cards(on);
    call.start();
    call.ears_opened(1, T0);
    call.heard_turn("Fix the test.", T0);
    call.take_commands();
    call
}

fn says(text: &str) -> Command {
    Command::Speak {
        turn: 1,
        text: text.into(),
    }
}

/// The card is read back; once said, the call listens for its answer.
fn shown(call: &mut Call, card: &Card) -> Vec<Command> {
    call.card(1, Some(card));
    let commands = call.take_commands();
    call.spoken(1, T0 + 500);
    commands
}

fn sent(commands: &[Command]) -> Vec<(String, CardAnswer)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Card { request_id, answer, .. } => Some((request_id.clone(), answer.clone())),
            _ => None,
        })
        .collect()
}

/// (none) --low-risk card--> ReadingBack --said--> Listening --"approve"--> Answered.
#[test]
fn a_low_risk_card_is_read_back_and_a_clear_verb_approves_it() {
    let mut call = asked(true);
    let card = bash("req-1", "cargo test");
    assert_eq!(
        shown(&mut call, &card),
        [says(&cards::read_back(&card)), Command::Finish { turn: 1 }]
    );
    assert_eq!(call.state(), VoiceState::NeedsYou);
    call.heard_turn("Yes, approve.", T0 + 1_000);
    let commands = call.take_commands();
    assert_eq!(
        sent(&commands),
        [("req-1".into(), CardAnswer::Allow { confirm: false })]
    );
    assert!(commands.contains(&says(cards::APPROVED)), "{commands:?}");
    assert!(
        commands.iter().all(|command| !matches!(command, Command::Ask { .. })),
        "the answer is not a message to the session"
    );
    call.spoken(1, T0 + 1_500);
    assert_eq!(call.state(), VoiceState::Thinking, "the agent goes on");
}

/// Listening --aside--> Speaking the aside --said--> Listening again: "status" or "say more" never answers the card.
#[test]
fn an_aside_while_a_card_waits_is_said_beside_it_and_the_card_still_listens() {
    let mut call = asked(true);
    shown(&mut call, &question("req-1", "Which database?"));
    assert!(call.card_waits());
    assert!(call.beside_card(&["Running the tests.".into()]));
    let commands = call.take_commands();
    assert!(sent(&commands).is_empty(), "{commands:?}");
    assert!(commands.contains(&says("Running the tests.")), "{commands:?}");
    assert!(!call.card_waits(), "not while it speaks");
    call.spoken(1, T0 + 1_500);
    assert_eq!(call.state(), VoiceState::NeedsYou);
    assert!(call.card_waits());
    assert!(
        call.beside_card(&[]),
        "an aside with nothing to say is still not the answer"
    );
    assert!(call.take_commands().is_empty());
    call.heard_turn("Postgres.", T0 + 2_000);
    assert_eq!(
        sent(&call.take_commands()),
        [("req-1".into(), CardAnswer::Text("Postgres.".into()))]
    );
}

/// With no card waiting, an aside is not taken here.
#[test]
fn beside_card_takes_nothing_without_a_waiting_card() {
    let mut call = asked(true);
    assert!(!call.card_waits());
    assert!(!call.beside_card(&["Running the tests.".into()]));
    assert!(call.take_commands().is_empty());
}

/// Thinking --note--> Speaking --card--> (read-back queued) --note said--> Speaking the read-back --said--> Listening.
#[test]
fn a_card_during_a_progress_note_is_read_back_after_it_and_binds_only_then() {
    let mut call = asked(true);
    assert!(call.note(1, "The tests ran."));
    call.take_commands();
    let card = bash("req-1", "cargo test");
    call.card(1, Some(&card));
    let during = call.take_commands();
    assert!(
        !during.contains(&says(&cards::read_back(&card))),
        "the note is not talked over: {during:?}"
    );
    assert!(!call.card_waits());
    call.spoken(1, T0 + 500);
    assert_eq!(
        call.take_commands(),
        [says(&cards::read_back(&card)), Command::Finish { turn: 1 }]
    );
    assert!(!call.card_waits(), "words bind once the read-back is said");
    call.spoken(1, T0 + 1_000);
    assert!(call.card_waits());
    call.heard_turn("Approve.", T0 + 1_500);
    assert_eq!(
        sent(&call.take_commands()),
        [("req-1".into(), CardAnswer::Allow { confirm: false })]
    );
}

/// Listening --"deny"--> Answered.
#[test]
fn deny_denies() {
    let mut call = asked(true);
    shown(&mut call, &bash("req-1", "cargo test"));
    call.heard_turn("Deny.", T0 + 1_000);
    assert_eq!(sent(&call.take_commands()), [("req-1".into(), CardAnswer::Deny)]);
}

/// Listening --unclear--> ReadingBack (asked again) --said--> Listening --unclear--> Screen; the words then go to the
/// session as A's steer would.
#[test]
fn an_unclear_answer_is_asked_again_once_then_left_for_the_screen() {
    let mut call = asked(true);
    shown(&mut call, &bash("req-1", "cargo test"));
    call.heard_turn("Yes.", T0 + 1_000);
    let again = call.take_commands();
    assert!(sent(&again).is_empty());
    assert!(again.contains(&says(cards::ASK_AGAIN)), "{again:?}");
    call.spoken(1, T0 + 1_500);
    call.heard_turn("Hmm, maybe.", T0 + 2_000);
    let left = call.take_commands();
    assert!(sent(&left).is_empty());
    assert!(left.contains(&says(cards::LEFT)), "{left:?}");
    call.spoken(1, T0 + 2_500);
    assert_eq!(call.state(), VoiceState::NeedsYou);
    // Past the echo's tail: "approve" is in what Nexus said last.
    call.heard_turn("Approve.", T0 + 2_500 + ECHO_TAIL_MS + 1);
    let late = call.take_commands();
    assert!(
        sent(&late).is_empty(),
        "left for the screen: voice no longer answers it"
    );
    assert!(
        late.iter()
            .any(|command| matches!(command, Command::Ask { turn: 2, .. }))
    );
}

/// A risky card: "approve" asks Touch ID too; "deny" needs nothing more.
#[test]
fn a_risky_card_is_approved_only_with_touch_id() {
    let mut call = asked(true);
    shown(&mut call, &bash("req-1", "gh pr merge 12"));
    call.heard_turn("Approve.", T0 + 1_000);
    let commands = call.take_commands();
    assert_eq!(sent(&commands), [("req-1".into(), CardAnswer::Allow { confirm: true })]);
    assert!(commands.contains(&says(cards::CONFIRM)), "{commands:?}");

    let mut call = asked(true);
    shown(&mut call, &bash("req-2", "git push origin main"));
    call.heard_turn("No.", T0 + 1_000);
    assert_eq!(sent(&call.take_commands()), [("req-2".into(), CardAnswer::Deny)]);
}

/// (none) --screen card--> Screen: read back, and no word answers it.
#[test]
fn a_plan_is_read_back_and_left_for_the_screen() {
    let mut call = asked(true);
    let plan = Card {
        request_id: "req-1".into(),
        tool: "ExitPlanMode".into(),
        summary: "Plan".into(),
        input: json!({}),
        review: Default::default(),
    };
    shown(&mut call, &plan);
    call.heard_turn("Approve.", T0 + 1_000);
    assert!(sent(&call.take_commands()).is_empty());
}

/// A question takes the person's words as its answer, bound to its id.
#[test]
fn a_question_takes_free_speech() {
    let mut call = asked(true);
    let card = question("req-q", "Which database?");
    assert_eq!(shown(&mut call, &card)[0], says("The agent asks: Which database?"));
    call.heard_turn("Postgres, the managed one.", T0 + 1_000);
    let commands = call.take_commands();
    assert_eq!(
        sent(&commands),
        [("req-q".into(), CardAnswer::Text("Postgres, the managed one.".into()))]
    );
    call.end(T0 + 2_000);
    call.relay_ended(1, VoiceReply::unanswered(), T0 + 2_000);
    let record = call.record().expect("nothing is still coming");
    assert!(
        record
            .turns
            .iter()
            .any(|turn| turn.who == Who::You && turn.text == "Postgres, the managed one."),
        "the answer is in the record"
    );
}

/// A newer card replaces the older one: a "yes" said before its read-back ends never answers it, and the older id is
/// never answered either.
#[test]
fn a_late_answer_never_reaches_a_newer_card() {
    let mut call = asked(true);
    shown(&mut call, &bash("req-1", "cargo test"));
    // The older card is answered on the screen, and a newer one waits.
    call.card(1, None);
    call.card(1, Some(&bash("req-2", "cargo build")));
    let reading = call.take_commands();
    assert!(matches!(reading.first(), Some(Command::Speak { .. })));
    assert_eq!(call.state(), VoiceState::Speaking, "the newer card is being read back");
    call.heard_words("approve", T0 + 600);
    call.heard_turn("Approve.", T0 + 700);
    let commands = call.take_commands();
    assert!(sent(&commands).is_empty(), "{commands:?}");
}

/// The same card read again changes nothing: it is read back once.
#[test]
fn a_card_is_read_back_once() {
    let mut call = asked(true);
    let card = bash("req-1", "cargo test");
    shown(&mut call, &card);
    call.card(1, Some(&card));
    assert!(call.take_commands().is_empty());
}

/// With "Answer cards by voice" off, a card changes nothing in the call: Change A's behaviour.
#[test]
fn off_a_card_is_not_answered() {
    let mut call = asked(false);
    call.card(1, Some(&bash("req-1", "cargo test")));
    assert!(call.take_commands().is_empty());
    call.waits(1, "The agent needs you in the session: cargo test.");
    call.take_commands();
    call.spoken(1, T0 + 500);
    call.heard_turn("Approve.", T0 + 1_000);
    let commands = call.take_commands();
    assert!(sent(&commands).is_empty());
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::Ask { turn: 2, .. }))
    );
}
