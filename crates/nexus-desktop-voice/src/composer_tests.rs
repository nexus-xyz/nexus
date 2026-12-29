use super::*;

#[test]
fn the_box_says_where_the_call_is() {
    assert_eq!(word(VoiceState::Listening, false, false).text, "Listening…");
    assert_eq!(word(VoiceState::Thinking, false, false).text, "Thinking…");
    assert_eq!(
        word(VoiceState::Thinking, false, true).text,
        "Working on it… say \"status\" any time"
    );
    assert_eq!(word(VoiceState::Speaking, false, false).text, "Nexus is speaking…");
    assert_eq!(word(VoiceState::PoorConnection, false, false).text, "Reconnecting…");
}

#[test]
fn muted_wins_and_only_cant_hear_is_red() {
    let muted = word(VoiceState::Speaking, true, true);
    assert_eq!(muted.text, "Muted. Nexus can't hear you");
    assert!(!muted.error);
    let deaf = word(VoiceState::CantHear, false, false);
    assert_eq!(deaf.text, "Can't hear you. Check your microphone");
    assert!(deaf.error);
}

#[test]
fn the_hint_shows_only_while_nexus_speaks() {
    assert!(hint(VoiceState::Speaking));
    for state in [VoiceState::Listening, VoiceState::Thinking, VoiceState::Muted] {
        assert!(!hint(state));
    }
}

#[test]
fn a_poor_connection_and_a_refused_microphone_get_notices_and_silence_does_not() {
    assert_eq!(
        notice(VoiceState::PoorConnection, Some(call::POOR_CONNECTION)),
        Some(Notice::PoorConnection)
    );
    assert_eq!(
        notice(VoiceState::CantHear, Some(call::DENIED)),
        Some(Notice::MicDenied)
    );
    assert_eq!(notice(VoiceState::CantHear, Some(call::SILENT)), None);
    assert_eq!(
        notice(VoiceState::Listening, Some(call::UNANSWERED_TEXT)),
        Some(Notice::Problem(call::UNANSWERED_TEXT.into()))
    );
    assert_eq!(notice(VoiceState::Listening, None), None);
}

#[test]
fn a_word_holds_300_ms_before_the_next_replaces_it() {
    let listening = word(VoiceState::Listening, false, false);
    let thinking = word(VoiceState::Thinking, false, false);
    let mut hold = WordHold::new(listening, 0);
    assert_eq!(hold.offer(thinking, 100), Some(200), "too soon: wait the rest");
    assert_eq!(hold.shown(), listening);
    assert_eq!(hold.offer(thinking, 300), None);
    assert_eq!(hold.shown(), thinking);
    assert_eq!(
        hold.previous(),
        Some(listening),
        "the old word leaves as the new arrives"
    );
    // A flip back within the hold waits, so Listening → Thinking → Listening never flickers.
    assert_eq!(hold.offer(listening, 350), Some(250));
    assert_eq!(hold.offer(thinking, 360), None, "the same word again changes nothing");
}
