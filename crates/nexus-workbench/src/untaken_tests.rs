use serde_json::json;

use super::*;

/// When the log starts. Each event comes a second after the one before it.
const START: i64 = 1_766_700_000_000;

fn at(seq: i64) -> i64 {
    START + seq * 1000
}

fn log(events: Vec<WbEvent>) -> Vec<StoredEvent> {
    let rows = events.into_iter().zip(1..);
    rows.map(|(event, seq)| StoredEvent {
        thread_id: "t".into(),
        seq,
        at: at(seq),
        event,
    })
    .collect()
}

fn user(text: &str) -> WbEvent {
    WbEvent::User {
        text: text.into(),
        images: vec![],
        from: None,
        inbox_ids: vec![],
    }
}

fn start() -> WbEvent {
    WbEvent::TurnStart { turn_id: "u".into() }
}

fn work() -> WbEvent {
    WbEvent::Text {
        id: "m".into(),
        text: "Working.".into(),
        parent: None,
    }
}

fn end(status: TurnStatus) -> WbEvent {
    WbEvent::TurnEnd {
        turn_id: "u".into(),
        status,
        cost_usd: None,
        duration_ms: 0,
        error: None,
        cursor: None,
    }
}

fn read(seq: i64) -> WbEvent {
    WbEvent::Read { seq }
}

/// `events`, and then the stop.
fn cut(mut events: Vec<WbEvent>, by: Cut) -> Vec<StoredEvent> {
    events.extend([
        end(TurnStatus::Interrupted),
        NoticeKind::Cut { by }.notice("Nexus closed."),
    ]);
    log(events)
}

fn texts(rows: &[(i64, &str)]) -> Transcript {
    Transcript::Texts(rows.iter().map(|(seq, text)| (at(*seq), (*text).to_owned())).collect())
}

fn judged(events: &[StoredEvent], started: bool, transcript: Transcript) -> Untaken {
    cut_turn(events).map_or_else(Untaken::default, |turn| judge(turn, &[], started, || transcript))
}

fn lost(seqs: &[i64], opener: Option<i64>) -> Untaken {
    Untaken {
        lost: seqs.to_vec(),
        unsure: vec![],
        opener,
        ..Untaken::default()
    }
}

fn unsure(seq: i64, opener: Option<i64>) -> Untaken {
    Untaken {
        lost: vec![],
        unsure: vec![seq],
        opener,
        unwritten: false,
        stays: opener.is_some(),
    }
}

#[test]
fn a_turn_whose_message_the_agent_lacks_starts_again() {
    for by in [Cut::Closed, Cut::Quit, Cut::MachineStop] {
        let events = cut(vec![user("Fix it."), start()], by);
        assert_eq!(judged(&events, true, texts(&[])), lost(&[1], Some(1)), "{by:?}");
        // It opened the conversation, and wrote nothing of it: there is none to open again.
        let new = Untaken {
            unwritten: true,
            ..lost(&[1], Some(1))
        };
        assert_eq!(judged(&events, true, Transcript::Missing), new, "{by:?}");
        assert_eq!(
            judged(&events, false, Transcript::Unreadable),
            lost(&[1], Some(1)),
            "{by:?}"
        );
    }
}

/// The turn of a message that waited begins before the agent gets the message: only the turn's id says whose it is.
#[test]
fn a_waiting_message_whose_turn_was_cut_starts_again() {
    let begins = |seq| WbEvent::TurnStart {
        turn_id: message_turn_id("t", seq),
    };
    let done = || end(TurnStatus::Completed);
    // Two messages wait behind the first turn. The second turn answers the first of them, and the third is cut.
    let mut events = vec![user("one"), start(), work(), user("two"), user("three"), done()];
    events.extend([begins(4), WbEvent::QueueDelivered { seq: 4 }, work(), done(), begins(5)]);
    let events = cut(events, Cut::Quit);
    let judge = |owed: &[i64]| judge(cut_turn(&events).expect("cut"), owed, true, || texts(&[]));
    assert_eq!(judge(&[5]), lost(&[], Some(5)));
    // One that the agent is not owed is not given again.
    assert_eq!(judge(&[]), Untaken::default());
}

/// A message that waited reaches the agent's input long after it was sent. A stop before the agent read it loses it as
/// any other.
#[test]
fn an_older_message_that_was_given_last_is_not_forgotten() {
    let done = || end(TurnStatus::Completed);
    let hold = |held| WbEvent::QueueNoticeHold { seq: 4, held };
    let first = || vec![user("one"), start(), work(), user("two")];
    // A stop kept it, and the person or Nexus let it go.
    let mut let_go = first();
    let_go.extend([
        done(),
        start(),
        hold(true),
        end(TurnStatus::Interrupted),
        hold(false),
        start(),
    ]);
    let events = cut(let_go, Cut::Closed);
    assert_eq!(judged(&events, true, texts(&[])), lost(&[4], Some(4)));
    assert_eq!(judged(&events, true, texts(&[(10, "two")])), Untaken::default());
    // It waited through a turn that another message began.
    let mut waited = first();
    waited.extend([user("three"), done(), start(), work(), done(), start()]);
    waited.push(WbEvent::QueueDelivered { seq: 5 });
    let events = cut(waited, Cut::Closed);
    assert_eq!(judged(&events, true, texts(&[])), lost(&[5], Some(5)));
    assert_eq!(judged(&events, true, texts(&[(12, "three")])), Untaken::default());
}

#[test]
fn a_message_the_agent_has_does_not_go_twice() {
    // Not answered yet, and in the transcript: the turn goes on with Continue, whether the agent said that it read it or not.
    let told = cut(vec![user("Fix it."), start(), read(1)], Cut::Closed);
    let untold = cut(vec![user("Fix it."), start()], Cut::Closed);
    for events in [told, untold] {
        assert_eq!(judged(&events, true, texts(&[(2, "Fix it.")])), Untaken::default());
    }
    // It worked on it: nothing else is asked.
    let events = cut(vec![user("Fix it."), start(), work()], Cut::Closed);
    let asked = |events: &[StoredEvent]| judge(cut_turn(events).expect("cut"), &[], true, || panic!("not needed"));
    assert_eq!(asked(&events), Untaken::default());
}

#[test]
fn the_same_words_from_before_do_not_count() {
    let events = cut(
        vec![
            user("go on"),
            start(),
            work(),
            end(TurnStatus::Completed),
            user("go on"),
            start(),
        ],
        Cut::Closed,
    );
    assert_eq!(judged(&events, true, texts(&[(2, "go on")])), lost(&[5], Some(5)));
    // An earlier turn used the conversation: the agent opens it again itself.
    assert_eq!(judged(&events, true, Transcript::Missing), lost(&[5], Some(5)));
}

#[test]
fn a_message_for_the_running_turn_follows_it() {
    let events = cut(
        vec![user("Fix it."), start(), work(), user("And test it.")],
        Cut::Closed,
    );
    assert_eq!(judged(&events, true, texts(&[(2, "Fix it.")])), lost(&[4], None));
    // The agent said that it read it, and has it not.
    let events = cut(
        vec![user("Fix it."), start(), work(), user("And test it."), read(4)],
        Cut::Closed,
    );
    assert_eq!(judged(&events, true, texts(&[(2, "Fix it.")])), lost(&[4], None));
    let both = texts(&[(2, "Fix it."), (5, "And test it.")]);
    assert_eq!(judged(&events, true, both), Untaken::default());
}

#[test]
fn nexus_does_not_guess() {
    // Nexus cannot read this agent's transcript, or it said that it read the message and has no transcript.
    for by in [Cut::Closed, Cut::Quit, Cut::MachineStop] {
        let silent = cut(vec![user("Fix it."), start()], by);
        assert_eq!(
            judged(&silent, true, Transcript::Unreadable),
            unsure(1, Some(1)),
            "{by:?}"
        );
        let told = cut(vec![user("Fix it."), start(), read(1)], by);
        let found = judged(&told, true, Transcript::Missing);
        assert_eq!((found.unsure, found.unwritten), (vec![1], true), "{by:?}");
    }
    // The agent makes other words of a command, and a picture has none.
    for text in ["/review", ""] {
        let events = cut(vec![user(text), start()], Cut::Closed);
        assert_eq!(judged(&events, true, texts(&[])), unsure(1, Some(1)), "{text}");
    }
}

#[test]
fn only_the_turn_that_a_stop_cut_counts() {
    let none = |events: Vec<StoredEvent>| assert!(cut_turn(&events).is_none(), "{events:?}");
    none(log(vec![user("Fix it."), start(), work(), end(TurnStatus::Completed)]));
    // The person stopped it.
    none(log(vec![user("Fix it."), start(), end(TurnStatus::Interrupted)]));
    // It went on since.
    let mut events: Vec<WbEvent> = cut(vec![user("Fix it."), start()], Cut::Closed)
        .into_iter()
        .map(|stored| stored.event)
        .collect();
    events.extend([user("Fix it."), start(), end(TurnStatus::Completed)]);
    none(log(events));
}

/// A log of a Nexus that did not log what the agent read: its answered messages stay answered.
#[test]
fn old_answered_messages_stay_answered() {
    let events = cut(
        vec![
            user("One."),
            start(),
            work(),
            user("Two."),
            end(TurnStatus::Completed),
            start(),
            work(),
            end(TurnStatus::Completed),
            user("Three."),
            start(),
            work(),
        ],
        Cut::Closed,
    );
    assert_eq!(judged(&events, true, texts(&[])), Untaken::default());
}

#[test]
fn a_message_that_waits_already_starts_the_turn() {
    // The store still owes it: this start keeps it, and it is no news.
    let events = cut(vec![user("Fix it."), start()], Cut::Quit);
    let found = judge(cut_turn(&events).expect("cut"), &[1], true, || panic!("not needed"));
    assert_eq!(found, lost(&[], Some(1)));
    // An earlier start kept it, and asks the same again: nothing goes by itself when nobody can tell.
    let kept = |by_agent: Vec<WbEvent>| {
        let mut events = vec![user("Fix it."), start()];
        events.extend(by_agent);
        events.extend([
            end(TurnStatus::Interrupted),
            NoticeKind::Cut { by: Cut::Quit }.notice("Nexus closed."),
            WbEvent::QueueNoticeHold { seq: 1, held: true },
        ]);
        let turn = cut_turn(&log(events)).expect("cut");
        let found = judge(turn, &[1], true, || Transcript::Missing);
        assert_eq!((&found.lost, &found.unsure), (&vec![], &vec![]), "it is no news");
        (found.opener, found.stays)
    };
    assert_eq!(kept(vec![]), (Some(1), false));
    assert_eq!(kept(vec![read(1)]), (Some(1), true));
    // The person took it back.
    let mut events: Vec<WbEvent> = events.into_iter().map(|stored| stored.event).collect();
    events.push(WbEvent::QueueCancel { seq: 1 });
    assert_eq!(judged(&log(events), true, texts(&[])), Untaken::default());
}

#[test]
fn a_transcript_says_what_the_agent_took_in() {
    let time = "2025-12-25T22:00:00.500Z";
    let rows = [
        json!({"type": "queue-operation", "operation": "enqueue", "timestamp": time, "content": "only queued"}),
        json!({"type": "user", "timestamp": time, "message": {"role": "user", "content": "plain"}}),
        json!({"type": "user", "timestamp": time, "message": {"content": [{"type": "text", "text": "block"}]}}),
        json!({"type": "attachment", "timestamp": time, "attachment": {"type": "queued_command", "prompt": "joined"}}),
        json!({"type": "assistant", "timestamp": time, "message": {"content": [{"type": "text", "text": "answer"}]}}),
        json!({"type": "response_item", "timestamp": time,
            "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "codex"}]}}),
        json!({"type": "response_item", "timestamp": time,
            "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "reply"}]}}),
    ];
    let file = std::env::temp_dir().join(format!("nexus-untaken-{}.jsonl", uuid::Uuid::new_v4()));
    let whole: String = rows.iter().map(|row| format!("{row}\n")).collect();
    std::fs::write(&file, format!("{whole}{{\"type\": \"user\", \"mess")).expect("write");
    let found = read_texts(&file).expect("read");
    let _ = std::fs::remove_file(&file);
    let words: Vec<&str> = found.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(words, ["plain", "block", "joined", "codex"]);
    assert_eq!(found[0].0 % 1000, 500, "in milliseconds");
}
