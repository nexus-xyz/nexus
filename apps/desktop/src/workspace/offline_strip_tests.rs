use super::{Where, copy};

#[test]
fn default_sentences_follow_where_the_session_runs() {
    assert_eq!(
        copy(None, &Where::Local),
        "You're offline. Sessions on this computer keep running; the rest reconnect when you're back."
    );
    assert_eq!(
        copy(None, &Where::Paired("Studio".into())),
        "You're offline. Sessions on Studio keep running; this view reconnects when you're back."
    );
    assert_eq!(
        copy(None, &Where::Cloud),
        "You're offline. Your cloud sessions keep running. Nexus reconnects when you're back."
    );
}

#[test]
fn a_screens_own_sentence_replaces_the_default() {
    assert_eq!(
        copy(Some("Messages send when you're back."), &Where::Cloud),
        "You're offline. Messages send when you're back."
    );
    assert_eq!(copy(Some("  "), &Where::Local), copy(None, &Where::Local));
}
