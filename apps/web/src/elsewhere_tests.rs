//! An address this app has no page for: what shows, and the ways out of it.

use super::*;

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn address(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| app.route_path().expect("an address"))
}

#[gpui_kit::test]
fn a_page_that_is_not_here_keeps_its_address_and_leads_back(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/usage"), cx));
    draw(cx);
    assert!(drawn("elsewhere", cx) && !drawn("composer-surface", cx));
    assert_eq!(address(&app, cx), "/acme/usage");

    // Settings open over it, and give it back.
    app.update(cx, |app, cx| app.open_settings(cx));
    draw(cx);
    assert!(drawn("settings", cx) && !drawn("elsewhere", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(drawn("elsewhere", cx));

    // The chat under it opens again, from Back and from its row.
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/sessions/cs_1"), cx));
    draw(cx);
    assert!(!drawn("elsewhere", cx) && drawn("composer-surface", cx));
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/usage"), cx));
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    assert!(!drawn("elsewhere", cx));

    // The Inbox takes its place.
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/usage"), cx));
    app.update(cx, |app, cx| app.show_inbox_page(cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/notifications");
    assert!(!drawn("elsewhere", cx));

    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/usage"), cx));
    app.update_in(cx, |app, window, cx| app.new_chat(window, cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme");
    assert!(!drawn("elsewhere", cx));
}
