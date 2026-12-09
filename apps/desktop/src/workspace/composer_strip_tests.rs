use super::*;

fn facts(view: StripView) -> StripFacts {
    StripFacts {
        view,
        plain: false,
        empty_chat: false,
        panel: false,
    }
}

#[test]
fn each_view_draws_its_own_strip() {
    assert_eq!(strip_kind(facts(StripView::Home)), StripKind::Home { plain: false });
    assert_eq!(
        strip_kind(StripFacts {
            plain: true,
            ..facts(StripView::Home)
        }),
        StripKind::Home { plain: true }
    );
    assert_eq!(strip_kind(facts(StripView::Code)), StripKind::Session);
    assert_eq!(strip_kind(facts(StripView::Chat)), StripKind::Chat);
    assert_eq!(strip_kind(facts(StripView::Other)), StripKind::None);
}

#[test]
fn an_empty_chat_names_where_it_runs_except_in_the_panel() {
    let empty = StripFacts {
        empty_chat: true,
        ..facts(StripView::Chat)
    };
    assert_eq!(strip_kind(empty), StripKind::NewChat);
    assert_eq!(strip_kind(StripFacts { panel: true, ..empty }), StripKind::Chat);
}

#[test]
fn send_waits_for_something_to_send_at_rest() {
    // Nothing typed: no Send, as Claude's composer.
    assert!(!send_shown(false, false, true, false, false));
    // Something typed: Send, even faded by a block or a budget.
    assert!(send_shown(true, false, true, false, false));
    assert!(send_shown(true, false, false, true, false));
}

#[test]
fn while_a_turn_runs_only_a_code_session_shows_send() {
    // A Code session queues with Send once it can send.
    assert!(send_shown(true, true, true, true, false));
    assert!(!send_shown(true, true, true, false, false));
    // A chat's Queue stands in for Send.
    assert!(!send_shown(true, true, false, true, false));
}

#[test]
fn a_session_just_started_keeps_the_homes_send() {
    assert!(send_shown(false, true, true, false, true));
}

#[test]
fn a_start_leaves_the_strip_its_home_showed() {
    assert_eq!(leaving_kind(StripKind::Chat, false), StripKind::NewChat);
    assert_eq!(leaving_kind(StripKind::Session, true), StripKind::Home { plain: true });
}
