//! Settings in the app's window: the way in and out, their address, and what a pick does. What a browser keeps is in
//! `saved_tests.rs` and in the browser cases (`qa/cases/9-preferences.mjs`).

use gpui_kit::Modifiers;
use nexus_session_types::reply_reveal::ReplyStreaming;

use super::*;
use crate::settings;

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn address(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| app.route_path().expect("an address"))
}

const SETTINGS: &str = "/acme/settings/preferences";

#[gpui_kit::test]
fn settings_open_over_the_chat_and_give_it_back(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    click("open-settings", cx);
    assert_eq!(address(&app, cx), SETTINGS);
    assert!(drawn("settings", cx) && drawn("settings-list", cx));
    assert!(
        !drawn("composer-surface", cx) && !drawn("person", cx),
        "the chat and its list are behind"
    );

    // Escape is Desktop's way back too. The chat kept its place.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    assert_eq!(shown(&app, cx), ["What is new?", "Not much."]);
    assert!(drawn("composer-surface", cx) && drawn("person", cx));
}

#[gpui_kit::test]
fn an_address_of_settings_opens_them_and_a_chat_leaves_them(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let settings = Route::parse("", "/acme/settings/members");
    app.update(cx, |app, cx| app.show(settings, cx));
    draw(cx);
    assert!(
        drawn("settings", cx),
        "a page that is not here yet opens the one that is"
    );
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/sessions/cs_1"), cx));
    draw(cx);
    assert!(!drawn("settings", cx) && drawn("composer-surface", cx));

    app.update(cx, |app, cx| app.open_settings(cx));
    app.update_in(cx, |app, window, cx| app.new_chat(window, cx));
    draw(cx);
    assert!(!drawn("settings", cx) && drawn("composer-surface", cx));
}

#[gpui_kit::test]
fn a_pick_of_show_replies_holds_for_the_open_chat(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    assert_eq!(cx.read(settings::replies), ReplyStreaming::Paragraph);
    app.update(cx, |app, cx| app.open_settings(cx));
    draw(cx);
    click("show-replies-Word", cx);
    assert_eq!(cx.read(settings::replies), ReplyStreaming::Word);
}
