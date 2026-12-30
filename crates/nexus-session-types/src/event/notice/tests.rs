use serde_json::json;

use super::*;

fn read(value: serde_json::Value) -> WbEvent {
    serde_json::from_value(value).expect("a notice row")
}

#[test]
fn a_row_reads_by_its_kind_and_an_old_row_by_its_words() {
    let quit = NoticeKind::Cut { by: Cut::Quit };
    let reworded = read(json!({"kind":"notice","text":"Nexus went away.","noticeKind":{"type":"cut","by":"quit"}}));
    assert_eq!(reworded.notice_kind(), Some(quit.clone()));
    let old = read(json!({"kind":"notice","text":"Stopped when Nexus quit."}));
    assert_eq!(old.notice_kind(), Some(quit));
    // A kind wins over words that once meant another.
    assert_eq!(
        NoticeKind::Moved.notice("Stopped when Nexus quit.").notice_kind(),
        Some(NoticeKind::Moved)
    );
    assert_eq!(WbEvent::notice("Mode: Ask first").notice_kind(), None);
}

#[test]
fn a_kind_this_build_does_not_know_reads_as_words_only() {
    let row = read(json!({"kind":"notice","text":"Something new.","noticeKind":{"type":"later","x":1}}));
    assert_eq!(row, WbEvent::notice("Something new."));
    // And a plain notice keeps the bytes it had before kinds, for readers older than them.
    assert_eq!(
        serde_json::to_value(WbEvent::notice("x")).expect("json"),
        json!({"kind":"notice","text":"x"})
    );
}

#[test]
fn a_row_says_whom_it_is_for_and_an_old_row_says_it_by_its_words() {
    let read_audience = |value| read(value).notice_audience();
    let marked = json!({"kind":"notice","text":"The agent used its own shell.","audience":"developer"});
    assert_eq!(read_audience(marked), Some(NoticeAudience::Developer));
    let old = json!({"kind":"notice","text":"Terminal bypass (own_shell): The agent has its own shell."});
    assert_eq!(read_audience(old), Some(NoticeAudience::Developer));
    let later = json!({"kind":"notice","text":"Something new.","audience":"later"});
    assert_eq!(read_audience(later), None);
    assert_eq!(WbEvent::notice("Mode: Ask first").notice_audience(), None);
}

#[test]
fn old_rows_read_as_the_kinds_their_words_had() {
    let resumed = |after| Some(NoticeKind::Resumed { after });
    let cases = [
        (
            "Nexus closed while this session was working.",
            Some(NoticeKind::Cut { by: Cut::Closed }),
        ),
        (
            "Stopped when this machine shut down.",
            Some(NoticeKind::Cut { by: Cut::MachineStop }),
        ),
        ("Nexus restarted; resuming your turn.", resumed(Resumed::Restart)),
        (
            "The machine restarted; resuming your turn.",
            resumed(Resumed::MachineRestart),
        ),
        (
            "Claude Code stopped unexpectedly. Resuming your turn.",
            resumed(Resumed::Crash),
        ),
        (
            "Codex stopped unexpectedly (exit 3). Resuming your turn.",
            resumed(Resumed::Crash),
        ),
        (
            "Codex stopped unexpectedly. Your next message resumes the session.",
            None,
        ),
        (
            "What the agent left running in the background stopped with it.",
            Some(NoticeKind::BackgroundEnded),
        ),
        (
            "Moved to a new worktree at /w, on branch b. The project's folder is clean.",
            Some(NoticeKind::Moved),
        ),
        (
            "Nexus interrupted the automatic turn because the crew spend cap was reached.",
            Some(NoticeKind::SpendStop),
        ),
        (
            "Codex compacted the conversation to fit its context window.",
            Some(NoticeKind::Compacted),
        ),
        ("Claude compacted the conversation, so re-read X.", None),
    ];
    for (text, kind) in cases {
        assert_eq!(legacy::kind(text), kind, "{text}");
    }
}

#[test]
fn a_silent_row_says_the_command_and_its_last_line_on_the_wire() {
    let notice = SilentNotice {
        id: "cmd-1".into(),
        name: "cargo test".into(),
        minutes: 15,
        last: Some("Continue? [y/N]".into()),
        delivered: true,
    };
    let wire = json!({"type":"silent","id":"cmd-1","name":"cargo test","minutes":15,"last":"Continue? [y/N]","delivered":true});
    assert_eq!(
        serde_json::to_value(NoticeKind::Silent(notice.clone())).expect("json"),
        wire
    );
    let no_line = json!({"type":"silent","id":"cmd-1","name":"","minutes":15,"delivered":false});
    assert_eq!(
        serde_json::from_value::<NoticeKind>(no_line).expect("kind"),
        NoticeKind::Silent(SilentNotice {
            name: String::new(),
            last: None,
            delivered: false,
            ..notice
        })
    );
}

#[test]
fn an_old_silent_row_reads_as_the_command_and_its_minutes() {
    let silent = |name: &str, delivered| {
        Some(NoticeKind::Silent(SilentNotice {
            id: "cmd-1".into(),
            name: name.into(),
            minutes: 15,
            last: None,
            delivered,
        }))
    };
    let cases = [
        (
            "The watched command \"cargo test\" (cmd-1) has printed nothing for 15 min; it may be hung. Check it with \
             terminal_read, or stop it with terminal_stop.",
            silent("cargo test", true),
        ),
        (
            "The watched command cmd-1 has printed nothing for 15 min; it may be hung. Check it with terminal_read, or \
             stop it with terminal_stop. The agent was not told: the session was halted or its agent was not running. \
             Send a message to tell it.",
            silent("", false),
        ),
        (
            "The watched command cmd-1 has printed nothing for 15 min; it may be hung. Check it with terminal_read, or \
             stop it with terminal_stop. Then more.",
            None,
        ),
    ];
    for (text, kind) in cases {
        assert_eq!(legacy::kind(text), kind, "{text}");
    }
}

#[test]
fn an_old_watch_row_reads_as_the_command_and_how_it_ended() {
    let watch = |id: &str, name: &str, end, delivered| {
        Some(NoticeKind::Watch(WatchNotice {
            id: id.into(),
            name: name.into(),
            end,
            delivered,
        }))
    };
    let cases = [
        (
            "The watched command \"cargo test\" (cmd-1) exited with code 101. Read its output with terminal_read.",
            watch("cmd-1", "cargo test", WatchEnd::Exited(101), true),
        ),
        (
            "The watched command \"echo (x) ) y\" (cmd-2) was stopped. Read its output with terminal_read.",
            watch("cmd-2", "echo (x) ) y", WatchEnd::Stopped, true),
        ),
        (
            "The watched command cmd-3 ended without an exit code. The agent was not told: the session was halted or \
             its agent was not running. Send a message to tell it.",
            watch("cmd-3", "", WatchEnd::NoCode, false),
        ),
        (
            "The watched command cmd-4 exited with code 0. The agent was not told: its turns ended before it read the \
             notice. Send a message to tell it.",
            watch("cmd-4", "", WatchEnd::Exited(0), false),
        ),
        (
            "The watched command cmd-1 exited with code x. Read its output with terminal_read.",
            None,
        ),
        ("The watched command cmd-1 exited with code 0.", None),
        (
            "This session reached its wake-up limit for watched commands. Send a message to let watched commands wake it again.",
            None,
        ),
    ];
    for (text, kind) in cases {
        assert_eq!(legacy::kind(text), kind, "{text}");
    }
}
