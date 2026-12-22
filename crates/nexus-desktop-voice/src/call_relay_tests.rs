//! A relayed call on a fake clock: its turns go to a place's own agent, whose answer streams back in pieces. The
//! commands stand in for the voice.

use super::*;

const T0: i64 = 1_000;

struct Harness {
    call: Call,
    log: Vec<Command>,
}

impl Harness {
    /// A relayed call that listens, and has asked "Fix the test." as turn 1.
    fn asked() -> Harness {
        let mut h = Harness {
            call: Call::relayed(T0),
            log: Vec::new(),
        };
        h.call.start();
        h.run();
        h.call.ears_opened(1, T0);
        h.call.heard_turn("Fix the test.", T0);
        h.run();
        assert_eq!(h.call.state(), VoiceState::Thinking);
        h
    }

    fn run(&mut self) -> Vec<Command> {
        let commands = self.call.take_commands();
        self.log.extend(commands.iter().cloned());
        commands
    }

    fn sentence(&mut self, text: &str) -> Vec<Command> {
        self.call.streamed(1, text);
        self.run()
    }

    fn said(text: &str) -> VoiceReply {
        VoiceReply::Said {
            say: text.into(),
            needs_you: false,
            messages: Vec::new(),
        }
    }
}

fn speak(text: &str) -> Command {
    Command::Speak {
        turn: 1,
        text: text.into(),
    }
}

fn more(text: &str) -> Command {
    Command::More {
        turn: 1,
        text: text.into(),
    }
}

const FINISH: Command = Command::Finish { turn: 1 };

#[test]
fn the_first_sentence_starts_the_voice_before_the_turn_ends() {
    let mut h = Harness::asked();
    assert_eq!(h.sentence("I found it."), [speak("I found it.")]);
    assert_eq!(h.call.state(), VoiceState::Speaking);
    assert_eq!(h.sentence("It's the parser."), [more("It's the parser.")]);
    assert!(h.call.waits_for(1), "the turn goes on");
}

#[test]
fn a_pause_ends_the_utterance_and_the_call_thinks_until_the_next_prose() {
    let mut h = Harness::asked();
    h.sentence("Running the tests.");
    h.call.paused(1);
    assert_eq!(h.run(), [FINISH]);
    h.call.spoken(1, T0 + 2_000);
    assert_eq!(
        h.call.state(),
        VoiceState::Thinking,
        "the agent works: the ring breathes"
    );
    // The next prose starts the voice again; the caption goes on after what was said.
    assert_eq!(h.sentence("Two failed."), [speak("Two failed.")]);
    assert_eq!(h.call.said, "Running the tests. Two failed.");
    h.call.progress(1, 1);
    assert_eq!(h.call.caption().0, "Running the tests. Two");
}

#[test]
fn prose_that_comes_while_the_voice_ends_its_utterance_follows_it() {
    let mut h = Harness::asked();
    h.sentence("Looking.");
    h.call.paused(1);
    h.run();
    assert!(h.sentence("Found it.").is_empty(), "queued while the voice ends");
    h.call.spoken(1, T0);
    assert_eq!(h.run(), [speak("Found it.")], "said next, and open for more");
    assert_eq!(h.sentence("Fixing."), [more("Fixing.")]);
}

#[test]
fn the_end_adds_its_line_to_what_is_said_once() {
    let mut h = Harness::asked();
    h.sentence("First point.");
    h.call.relay_ended(1, Harness::said("The rest is in the session."), T0);
    assert_eq!(h.run(), [more("The rest is in the session."), FINISH]);
    assert!(!h.call.waits_for(1));
    h.call.spoken(1, T0);
    assert_eq!(h.call.state(), VoiceState::Listening);
    h.call.end(T0);
    let record = h.call.record().expect("nothing is still coming");
    assert_eq!(
        record.turns.last().map(|turn| turn.text.as_str()),
        Some("First point. The rest is in the session.")
    );
}

#[test]
fn an_end_after_a_pause_is_said_once_the_voice_ends() {
    let mut h = Harness::asked();
    h.sentence("Working on it.");
    h.call.paused(1);
    h.run();
    h.call.relay_ended(1, Harness::said("The rest is in the session."), T0);
    assert!(h.run().is_empty(), "the voice still ends its utterance");
    h.call.spoken(1, T0);
    assert_eq!(h.run(), [speak("The rest is in the session."), FINISH]);
}

#[test]
fn a_turn_that_ends_with_nothing_said_says_its_line() {
    let mut h = Harness::asked();
    h.call.paused(1);
    assert!(h.run().is_empty(), "nothing to end");
    assert_eq!(h.call.state(), VoiceState::Thinking);
    h.call
        .relay_ended(1, Harness::said("Done. The details are in the session."), T0);
    assert_eq!(h.run(), [speak("Done. The details are in the session."), FINISH]);
}

#[test]
fn a_card_is_said_and_never_answered() {
    let mut h = Harness::asked();
    h.call.waits(1, "The agent needs you in the session: rm -rf build.");
    assert_eq!(
        h.run(),
        [speak("The agent needs you in the session: rm -rf build."), FINISH]
    );
    h.call.spoken(1, T0);
    assert_eq!(h.call.state(), VoiceState::NeedsYou);
    assert!(h.call.waits_for(1), "the turn is still the agent's");
    assert!(
        h.log
            .iter()
            .all(|command| !matches!(command, Command::Ask { turn: 2, .. }))
    );
    // Allowed in the session, the agent writes on.
    assert_eq!(h.sentence("Removed it."), [speak("Removed it.")]);
}

#[test]
fn talking_over_nexus_stops_the_voice_drops_the_queue_and_relays_the_next_turn() {
    let mut h = Harness::asked();
    h.sentence("First.");
    h.call.paused(1);
    h.run();
    h.sentence("Queued.");
    h.call.heard_words("wait please stop", T0);
    let hushed = h.run();
    assert!(hushed.contains(&Command::Hush));
    h.call.heard_turn("Wait, please stop.", T0);
    h.call.spoken(1, T0);
    assert!(
        h.run().iter().all(|command| !matches!(command, Command::Speak { .. })),
        "the queue is gone"
    );
    let timer = h
        .log
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::Later { timer, .. } => Some(*timer),
            _ => None,
        })
        .expect("the yield");
    h.call.fired(timer, T0 + YIELD_MS as i64);
    assert!(
        h.run().contains(&Command::Ask {
            turn: 3,
            words: "Wait, please stop.".into()
        }),
        "the next turn is relayed after the yield"
    );
    // The talked-over turn's prose and end change nothing.
    h.call.streamed(1, "Late.");
    h.call.relay_ended(1, Harness::said("Late end."), T0);
    assert!(h.run().is_empty());
    assert!(!h.call.waits_for(1));
}

fn turn_of(command: &Command) -> Option<u64> {
    match command {
        Command::Ask { turn, .. }
        | Command::Speak { turn, .. }
        | Command::More { turn, .. }
        | Command::Finish { turn } => Some(*turn),
        _ => None,
    }
}

/// Thinking --spoken turn, the agent at work--> Speaking the acknowledgement: the words go to the session as turn 2.
#[test]
fn speech_while_the_agent_works_is_a_steer_and_is_acknowledged() {
    let mut h = Harness::asked();
    h.call.paused(1);
    h.run();
    h.call.heard_turn("Use Postgres instead.", T0 + 1_000);
    assert_eq!(
        h.run(),
        [
            Command::Ask {
                turn: 2,
                words: "Use Postgres instead.".into()
            },
            Command::Speak {
                turn: 2,
                text: STEERED.into()
            },
            Command::Finish { turn: 2 },
        ],
        "kept, sent, and acknowledged"
    );
    assert_eq!(h.call.state(), VoiceState::Speaking);
    assert!(h.call.waits_for(2), "the steer's answer is followed");
    // Speaking the acknowledgement --spoken, the agent still at work--> Thinking.
    h.call.spoken(2, T0 + 1_500);
    assert_eq!(h.call.state(), VoiceState::Thinking);
    // The steer's answer is said as it streams, after the acknowledgement.
    h.call.streamed(2, "Switched to Postgres.");
    assert_eq!(
        h.run(),
        [Command::Speak {
            turn: 2,
            text: "Switched to Postgres.".into()
        }]
    );
}

/// The acknowledgement is for the ear only: the record keeps the person's words and the agent's answer.
#[test]
fn the_acknowledgement_stays_out_of_the_record() {
    let mut h = Harness::asked();
    h.sentence("Looking at the parser.");
    h.call.paused(1);
    h.run();
    h.call.spoken(1, T0 + 500);
    h.call.heard_turn("Check the lexer too.", T0 + 1_000);
    h.run();
    // The place stops following turn 1 once the steer goes out (`session_voice.rs`).
    h.call.relay_ended(1, VoiceReply::unanswered(), T0 + 1_000);
    h.call.spoken(2, T0 + 1_500);
    h.call.streamed(2, "The lexer is fine.");
    h.call.relay_ended(2, Harness::said(""), T0 + 2_000);
    h.run();
    h.call.spoken(2, T0 + 2_500);
    h.call.end(T0 + 3_000);
    let record = h.call.record().expect("nothing is still coming");
    let turns: Vec<(Who, &str)> = record.turns.iter().map(|turn| (turn.who, turn.text.as_str())).collect();
    assert_eq!(
        turns,
        [
            (Who::You, "Fix the test."),
            (Who::Nexus, "Looking at the parser."),
            (Who::You, "Check the lexer too."),
            (Who::Nexus, "The lexer is fine."),
        ]
    );
}

/// Talked over while it says the acknowledgement: the record still leaves it out.
#[test]
fn an_acknowledgement_talked_over_stays_out_of_the_record() {
    let mut h = Harness::asked();
    h.call.paused(1);
    h.call.heard_turn("Use Postgres.", T0 + 1_000);
    h.run();
    h.call.relay_ended(1, VoiceReply::unanswered(), T0 + 1_000);
    h.call.progress(2, 2);
    h.call.heard_words("and add an index", T0 + 1_200);
    assert!(h.run().contains(&Command::Hush));
    h.call.end(T0 + 2_000);
    h.call.relay_ended(2, VoiceReply::unanswered(), T0 + 2_000);
    let record = h.call.record().expect("nothing is still coming");
    assert!(
        record
            .turns
            .iter()
            .all(|turn| turn.text != STEERED && turn.who == Who::You),
        "{:?}",
        record.turns
    );
}

/// The acknowledgement heard back through the microphone is not a second steer.
#[test]
fn the_acknowledgement_heard_back_is_not_a_steer() {
    let mut h = Harness::asked();
    h.call.paused(1);
    h.call.heard_turn("Use Postgres.", T0 + 1_000);
    h.run();
    h.call.spoken(2, T0 + 1_500);
    h.call.heard_turn("Got it.", T0 + 2_000);
    assert!(h.run().is_empty(), "the echo is dropped");
    assert!(!h.call.waits_for(3));
}

/// Thinking --typed turn, the agent at work--> Thinking: typed words are a steer too, with nothing said.
#[test]
fn typed_words_while_the_agent_works_are_a_steer_said_nothing() {
    let mut h = Harness::asked();
    h.call.type_words("Skip the slow tests.", T0 + 1_000);
    let commands = h.run();
    assert_eq!(
        commands,
        [Command::Ask {
            turn: 2,
            words: "Skip the slow tests.".into()
        }]
    );
    assert_eq!(h.call.state(), VoiceState::Thinking);
    assert!(commands.iter().all(|command| turn_of(command) == Some(2)));
}

/// The Assistant's own ask cannot take a steer: speech while it thinks is still not a turn.
#[test]
fn the_assistants_call_takes_no_steer_while_it_thinks() {
    let mut call = Call::new(T0);
    call.start();
    call.take_commands();
    call.ears_opened(1, T0);
    call.heard_turn("What's the weather?", T0);
    call.take_commands();
    assert_eq!(call.state(), VoiceState::Thinking);
    call.heard_turn("And tomorrow?", T0 + 500);
    assert!(call.take_commands().is_empty());
    assert_eq!(call.state(), VoiceState::Thinking);
}
