//! The search over the page, in the app's own window.

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use nexus_client_core::search::SearchHit;

use super::*;

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn hit(group: &str, entity: &str, id: &str, title: &str, url: &str) -> SearchHit {
    SearchHit {
        group: group.into(),
        entity: entity.into(),
        id: id.into(),
        title: title.into(),
        subtitle: None,
        url: url.into(),
    }
}

/// Nexus answers `query` with a chat that the page lists too, and with a person.
fn answer(app: &Entity<NexusWeb>, query: &str, cx: &mut VisualTestContext) {
    let hits = vec![
        hit("Chats", "session", "cs_2", "Trip to Lisbon", "/app/acme/sessions/cs_2"),
        hit("People", "member", "u_2", "Lis Berg", "/app/acme/people/u_2"),
    ];
    app.update(cx, |app, cx| app.answer_search(query.into(), Ok(hits), cx));
    draw(cx);
}

fn open(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    draw(cx);
    app.read_with(cx, |app, _| app.open().id.clone())
}

#[gpui_kit::test]
fn the_key_opens_the_latest_sessions_and_enter_opens_the_one_picked(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(None, cx);
    cx.simulate_keystrokes("ctrl-k");
    // Two sessions, and two actions. A session on a person's computer is not one of the web's.
    assert!(drawn("search", cx) && drawn("search-row-3", cx) && !drawn("search-row-4", cx));
    cx.simulate_keystrokes("down enter");
    server.settle(cx);
    assert_eq!(open(&app, cx).as_deref(), Some("cs_1"), "the older of the two");
    assert!(!drawn("search", cx));
}

#[gpui_kit::test]
fn words_find_a_session_once_and_a_person_opens_in_a_new_tab(cx: &mut TestAppContext) {
    let (app, _, _, cx) = signed_in(Some("cs_1"), cx);
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("lis");
    assert!(
        drawn("search-row-0", cx) && !drawn("search-row-1", cx),
        "what the page knows shows at once"
    );
    answer(&app, "li", cx);
    assert!(!drawn("search-row-1", cx), "an answer for older words is late");
    answer(&app, "lis", cx);
    assert!(drawn("search-row-1", cx) && !drawn("search-row-2", cx));
    let person = cx.debug_bounds("search-row-1").expect("the person").center();
    cx.simulate_click(person, Modifiers::default());
    assert_eq!(cx.opened_url().as_deref(), Some("/app/acme/people/u_2"));
    assert_eq!(open(&app, cx).as_deref(), Some("cs_1"), "the open chat stays");
}

#[gpui_kit::test]
fn escape_closes_it_and_the_typing_goes_to_the_message(cx: &mut TestAppContext) {
    let (app, _, _, cx) = signed_in(Some("cs_1"), cx);
    cx.simulate_input("half ");
    let button = cx.debug_bounds("search-button").expect("the head's button").center();
    cx.simulate_click(button, Modifiers::default());
    cx.simulate_input("zzz");
    app.update(cx, |app, cx| {
        app.answer_search("zzz".into(), Err(Failure::Other("busy".into())), cx);
    });
    assert!(drawn("search", cx) && !drawn("search-row-0", cx));
    cx.simulate_keystrokes("escape");
    assert!(!drawn("search", cx));
    cx.simulate_input("done");
    let text = app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    assert_eq!(text, "half done");
    // The key closes it too.
    cx.simulate_keystrokes("ctrl-k");
    assert!(drawn("search", cx));
    cx.simulate_keystrokes("ctrl-k");
    assert!(!drawn("search", cx));
}
