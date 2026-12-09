use super::*;

fn asked(text: &str) -> Line<'_> {
    Line {
        user: true,
        text,
        streaming: false,
        stopped: false,
        error: None,
    }
}

fn answer(text: &str, streaming: bool) -> Line<'_> {
    Line {
        user: false,
        text,
        streaming,
        stopped: false,
        error: None,
    }
}

fn said(reply: Option<VoiceReply>) -> String {
    match reply {
        Some(VoiceReply::Said { say, needs_you, .. }) => {
            assert!(!needs_you);
            say
        }
        other => panic!("a spoken reply, not {other:?}"),
    }
}

#[test]
fn the_answer_to_the_spoken_message_is_said_once_it_ends() {
    let relay = ChatRelay::new(1, 2);
    let mut lines = vec![
        asked("Earlier"),
        answer("An earlier answer.", false),
        asked("What is Nexus?"),
        answer("Nexus is", true),
    ];
    assert_eq!(relay.follow(&lines), None, "it still streams");
    lines[3] = answer("Nexus is a workbench for agents.", false);
    assert_eq!(said(relay.follow(&lines)), "Nexus is a workbench for agents.");
}

#[test]
fn a_message_waiting_in_the_queue_is_not_answered_yet() {
    let relay = ChatRelay::new(1, 2);
    let lines = vec![asked("Earlier"), answer("Still going", true)];
    assert_eq!(
        relay.follow(&lines),
        None,
        "the earlier answer streams, the spoken one waits"
    );
    assert_eq!(ChatRelay::new(1, 9).follow(&lines), None, "messages reloaded fewer");
}

#[test]
fn a_long_answer_says_the_rest_is_in_the_chat() {
    let long = "First point is short. ".repeat(30);
    let lines = vec![asked("go"), answer(&long, false)];
    assert!(said(ChatRelay::new(1, 0).follow(&lines)).ends_with("The rest is in the chat."));
    let empty = vec![asked("go"), answer("", false)];
    assert_eq!(
        said(ChatRelay::new(1, 0).follow(&empty)),
        "Done. The details are in the chat."
    );
}

#[test]
fn a_stopped_and_a_failed_answer_are_said_plainly() {
    let mut stopped = answer("Half", false);
    stopped.stopped = true;
    assert_eq!(said(ChatRelay::new(1, 0).follow(&[asked("go"), stopped])), STOPPED);
    let mut failed = answer("", false);
    failed.error = Some("\nThe model is overloaded");
    assert_eq!(
        said(ChatRelay::new(1, 0).follow(&[asked("go"), failed])),
        "The answer failed: The model is overloaded. It's in the chat."
    );
}
