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

#[gpui_kit::test]
fn a_search_over_settings_gives_them_the_keys_back_and_a_session_leaves_them(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    click("open-settings", cx);
    click("search-button", cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(
        drawn("settings", cx) && !drawn("search", cx),
        "Escape was for the search"
    );
    cx.simulate_input("typed");
    let typed = app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    assert_eq!(typed, "", "the message behind Settings takes no words");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!drawn("settings", cx), "this Escape was for Settings");

    // The session that is behind Settings.
    click("open-settings", cx);
    cx.simulate_keystrokes("ctrl-k");
    let to = crate::search::To::Session("cs_1".into());
    app.update(cx, |app, cx| {
        let search = app.search.as_ref().expect("the search").search.clone();
        search.update(cx, |_, cx| cx.emit(crate::search::Told::Go(to)));
    });
    draw(cx);
    assert!(!drawn("settings", cx) && drawn("composer-surface", cx));
    cx.simulate_input("my words");
    let typed = app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    assert_eq!(typed, "my words", "the caret is in the message");
}

#[gpui_kit::test]
fn the_switchers_key_opens_no_menu_that_settings_hide(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    app.update(cx, |app, cx| {
        let none = || Box::pin(std::future::pending()) as futures::future::LocalBoxFuture<'static, _>;
        app.read_orgs = Some(std::rc::Rc::new(none));
        cx.notify();
    });
    draw(cx);
    click("open-settings", cx);
    cx.simulate_keystrokes("ctrl-alt-o");
    assert!(app.read_with(cx, |app, _| app.shell.org_menu.is_none()));
    cx.simulate_keystrokes("escape");
    draw(cx);
    cx.simulate_keystrokes("ctrl-alt-o");
    assert!(
        app.read_with(cx, |app, _| app.shell.org_menu.is_some()),
        "with the sidebar back, it opens"
    );
}

#[gpui_kit::test]
fn a_picked_theme_draws_the_page_and_the_arrow_keys_pick_the_next(cx: &mut TestAppContext) {
    let (_app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let dark = |cx: &mut VisualTestContext| cx.update(|window, cx| crate::shell::palette(window, cx).dark);
    click("open-settings", cx);
    click("theme-Dark", cx);
    assert!(dark(cx));
    click("theme-Light", cx);
    assert!(!dark(cx));
    // From Light to Dark, and round to System.
    cx.simulate_keystrokes("right");
    draw(cx);
    assert!(dark(cx), "the next card is picked");
    cx.simulate_keystrokes("right");
    draw(cx);
    assert_eq!(
        cx.read(crate::shell::theme),
        nexus_desktop_ui::palette::ThemeChoice::System
    );
}

#[gpui_kit::test]
fn a_picked_width_holds_for_the_chat_behind_settings(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let wide = |cx: &mut VisualTestContext| cx.debug_bounds("composer-surface").expect("a composer").size.width;
    let standard = wide(cx);
    click("open-settings", cx);
    assert!(app.read_with(cx, |app, _| app.width_sliders().is_none()));
    click("chat-width-Custom", cx);
    assert!(
        app.read_with(cx, |app, _| app.width_sliders().is_some()),
        "Custom has its sliders"
    );
    click("chat-width-FitWindow", cx);
    assert!(app.read_with(cx, |app, _| app.width_sliders().is_none()));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(wide(cx) > standard, "{:?} over {standard:?}", wide(cx));
}

#[gpui_kit::test]
fn the_languages_menu_takes_the_keys_before_settings_do(cx: &mut TestAppContext) {
    let (_app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    click("open-settings", cx);
    click("language-picker", cx);
    assert!(drawn("language-row-pt-BR", cx) && drawn("language-row-es", cx));
    cx.simulate_input("span");
    draw(cx);
    assert!(drawn("language-row-es", cx) && !drawn("language-row-pt-BR", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(drawn("settings", cx), "Escape was for the menu");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!drawn("settings", cx));
}

#[gpui_kit::test]
fn the_search_over_the_list_has_the_keys_and_shows_the_setting(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    click("open-settings", cx);
    cx.simulate_input("streaming");
    draw(cx);
    assert!(drawn("settings-hit-0", cx) && !drawn("settings-hit-1", cx));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.settings.fields.highlighted_target()),
        Some("show-replies")
    );
    // The first Escape in the search clears it, the second leaves.
    click("settings-search", cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(drawn("settings", cx) && !drawn("settings-hit-0", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!drawn("settings", cx) && drawn("composer-surface", cx));
}

/// An account whose reads all answer `answer`.
struct Answers(serde_json::Value);

impl nexus_desktop_account::Account for Answers {
    fn read(&self, _: &str, mut heard: nexus_desktop_account::Heard, cx: &mut gpui_kit::App) {
        let answer = self.0.clone();
        cx.spawn(async move |cx| cx.update(|cx| heard(Ok(answer), cx))).detach();
    }
    fn open_web(&self, _: &str, _: &mut gpui_kit::App) {}
    fn leaves_for_browser(&self) -> bool {
        false
    }
}

#[gpui_kit::test]
fn a_page_of_the_account_has_its_address_and_needs_the_account(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let repositories = || Route::parse("", "/acme/settings/repositories");
    app.update(cx, |app, cx| {
        app.account = None;
        app.show(repositories(), cx);
    });
    draw(cx);
    assert_eq!(address(&app, cx), SETTINGS, "with nobody to ask, Preferences");
    app.update(cx, |app, cx| {
        app.account = Some(std::rc::Rc::new(Answers(serde_json::json!({
            "configured": true,
            "permissions": ["review.configure"],
            "repositories": [{ "id": "repo_1", "fullName": "acme/web", "url": "https://github.com/acme/web" }],
        }))));
        app.show(repositories(), cx);
    });
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/settings/repositories");
    assert!(drawn("repo-review-repo_1", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
}
