use nexus_workbench::event::{Decision, TurnStatus};

use super::*;

fn user(seq: i64, text: &str) -> Block {
    Block::User {
        seq,
        at: 0,
        text: text.into(),
        from: None,
        rewound: false,
        images: 0,
        image_data: Vec::new(),
    }
}

fn turn(seq: i64, status: TurnStatus) -> Block {
    Block::Turn {
        seq,
        at: 0,
        status,
        duration_ms: 0,
        cost_usd: None,
        tokens: 0,
        model: None,
        agent: None,
        reverted: false,
    }
}

fn approval(id: &str, summary: &str, answer: Option<Decision>) -> Block {
    Block::Approval {
        request_id: id.into(),
        tool: "Bash".into(),
        summary: summary.into(),
        description: None,
        input: serde_json::Value::Null,
        suggestions: Vec::new(),
        answer,
        moved: false,
        message: None,
    }
}

fn said(relayed: Option<Relayed>) -> (String, bool, bool) {
    let (finished, reply) = match relayed {
        Some(Relayed::Finished(reply)) => (true, reply),
        Some(Relayed::NeedsYou(reply)) => (false, reply),
        None => panic!("nothing relayed"),
    };
    let VoiceReply::Said { say, needs_you, .. } = reply else {
        panic!("a spoken reply")
    };
    (say, needs_you, finished)
}

#[test]
fn a_spoken_turn_goes_to_the_session_as_typed() {
    assert_eq!(session_message("  run the tests again \n"), "run the tests again");
}

#[test]
fn a_finished_turn_says_its_last_answer_short_and_names_the_code() {
    let mut relay = Relay::new(1, 10);
    let blocks = vec![
        // The turn before the call: never said.
        user(4, "earlier"),
        Block::Text("Old answer.".into()),
        turn(9, TurnStatus::Completed),
        user(11, "run the tests"),
        Block::Text("I'll run them now.".into()),
        Block::Text("**All 42 tests pass.** Here is the command:\n\n```sh\ncargo test\n```".into()),
        turn(14, TurnStatus::Completed),
    ];
    let (say, needs_you, finished) = said(relay.follow(&blocks));
    assert!(finished);
    assert!(!needs_you);
    assert_eq!(
        say,
        "All 42 tests pass. Here is the command: The code is in the session."
    );
}

#[test]
fn nothing_is_said_until_the_message_is_read_and_the_turn_ends() {
    let mut relay = Relay::new(1, 10);
    // Not read yet: a queued message is no `User` block.
    let queued = vec![
        user(4, "earlier"),
        Block::Queued {
            seq: 11,
            text: "fix it".into(),
        },
    ];
    assert_eq!(relay.follow(&queued), None);
    let working = vec![user(11, "fix it"), Block::Text("Looking.".into())];
    assert_eq!(relay.follow(&working), None);
}

#[test]
fn a_long_answer_is_cut_to_its_first_sentences() {
    let long = "First point is short. ".repeat(30);
    let spoken = brief(&long);
    assert!(spoken.ends_with("The rest is in the session."), "{spoken}");
    assert!(
        spoken.chars().count() <= BRIEF_CHARS + "The rest is in the session.".len() + 1,
        "{spoken}"
    );
    assert_eq!(brief("Done."), "Done.");
    let one = format!("{}.", "word ".repeat(100));
    assert!(brief(&one).ends_with("… The rest is in the session."));
}

#[test]
fn a_turn_without_words_an_interrupted_one_and_a_failed_one_are_said_plainly() {
    let silent = vec![user(11, "go"), turn(12, TurnStatus::Completed)];
    assert_eq!(said(Relay::new(1, 10).follow(&silent)).0, done(SESSION));
    let stopped = vec![
        user(11, "go"),
        Block::Text("Half".into()),
        turn(12, TurnStatus::Interrupted),
    ];
    assert_eq!(said(Relay::new(1, 10).follow(&stopped)).0, STOPPED);
    let failed = vec![
        user(11, "go"),
        Block::Error("\nRate limited by the provider\nmore".into(), None),
        turn(12, TurnStatus::Error),
    ];
    assert_eq!(
        said(Relay::new(1, 10).follow(&failed)).0,
        "The agent hit an error: Rate limited by the provider. It's in the session."
    );
}

#[test]
fn an_approval_is_said_once_and_left_for_the_person_then_the_end_is_said() {
    let mut relay = Relay::new(1, 10);
    let mut blocks = vec![
        user(11, "delete the build folder"),
        approval("r1", "rm -rf build", None),
    ];
    let (say, needs_you, finished) = said(relay.follow(&blocks));
    assert!(needs_you && !finished);
    assert_eq!(say, "The agent needs you in the session: rm -rf build.");
    // The next read says nothing new: the card waits in the session.
    assert_eq!(relay.follow(&blocks), None);
    // The person allowed it in the session; the turn ends and its answer is said.
    blocks[1] = approval("r1", "rm -rf build", Some(Decision::Allow));
    blocks.push(Block::Text("Removed the build folder.".into()));
    blocks.push(turn(15, TurnStatus::Completed));
    assert_eq!(
        said(relay.follow(&blocks)),
        ("Removed the build folder.".into(), false, true)
    );
}

#[test]
fn a_linked_sessions_message_is_not_the_persons() {
    let mut relay = Relay::new(1, 10);
    let blocks = vec![
        Block::User {
            seq: 11,
            at: 0,
            text: "from the lead".into(),
            from: Some(nexus_workbench::event::Sender::Session {
                thread_id: "lead".into(),
                title: "Lead".into(),
            }),
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        },
        turn(12, TurnStatus::Completed),
    ];
    assert_eq!(relay.follow(&blocks), None);
}

#[test]
fn a_chat_answer_is_said_short_with_the_rest_in_the_chat() {
    let long = "One sentence here. ".repeat(30);
    let VoiceReply::Said { say, needs_you, .. } = chat_reply(&long, None, false) else {
        panic!("said");
    };
    assert!(!needs_you);
    assert!(say.ends_with("The rest is in the chat."), "{say}");
    assert_eq!(
        chat_reply("Paris.", None, false),
        VoiceReply::Said {
            say: "Paris.".into(),
            needs_you: false,
            messages: Vec::new()
        }
    );
}

#[test]
fn a_stopped_failed_or_empty_chat_answer_says_how_it_ended() {
    let said = |reply: VoiceReply| match reply {
        VoiceReply::Said { say, .. } => say,
        VoiceReply::Problem { text, .. } => text,
    };
    assert_eq!(said(chat_reply("Half an", None, true)), CHAT_STOPPED);
    assert_eq!(said(chat_reply("", None, false)), CHAT_EMPTY);
    assert!(matches!(
        chat_reply("", Some("\nRate limited"), false),
        VoiceReply::Problem { text, .. } if text.starts_with("The answer failed: Rate limited")
    ));
}

#[test]
fn a_side_chats_turn_names_the_side_chat_as_its_place() {
    let mut relay = Relay::in_place(1, 10, "side chat");
    let long = "First point is short. ".repeat(30);
    let blocks = vec![user(11, "go"), Block::Text(long), turn(12, TurnStatus::Completed)];
    assert!(said(relay.follow(&blocks)).0.ends_with("The rest is in the side chat."));
    let silent = vec![user(11, "go"), turn(12, TurnStatus::Completed)];
    assert_eq!(
        said(Relay::in_place(1, 10, "side chat").follow(&silent)).0,
        "Done. The details are in the side chat."
    );
}
