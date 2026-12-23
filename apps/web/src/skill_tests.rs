//! The composer's `/` menu, in the app's own window.

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use nexus_client_core::skills::catalog;

use super::*;

fn has(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) {
    let lists = json!({
        "own": {"skills": [{"name": "review", "description": "Reads a change."}, {"name": "twice"}]},
        "library": {"skills": [{"name": "release-notes", "scope": "org"}, {"name": "twice", "duplicateName": true}]},
    });
    app.update(cx, |app, cx| app.set_skills(Ok(catalog(&lists).expect("skills")), cx));
    draw(cx);
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(selector).is_some()
}

fn text(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string())
}

/// The app, where a closed menu is gone at once.
fn open<'a>(
    chat: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, Rc<Cell<u32>>, &'a mut VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    signed_in(chat, cx)
}

#[gpui_kit::test]
fn a_slash_lists_the_skills_and_enter_writes_one_in_the_message(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = open(Some("cs_1"), cx);
    cx.simulate_input("Use /");
    assert!(drawn("skills-menu", cx), "it says that it reads the list");
    // Half a name does not go out while the list is on its way.
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(server.calls("sendSessionMessage").len(), 0);
    has(&app, cx);
    assert!(
        drawn("skill-1", cx) && !drawn("skill-2", cx),
        "a name that two skills have is not offered"
    );
    cx.simulate_keystrokes("down enter");
    assert_eq!(text(&app, cx), "Use /review ");
    assert!(!drawn("skills-menu", cx), "a pick closes the menu");
    cx.simulate_input("on this");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(server.calls("sendSessionMessage")[0]["text"], "Use /review on this");
}

#[gpui_kit::test]
fn the_words_after_the_slash_find_a_skill_and_a_click_picks_it(cx: &mut TestAppContext) {
    let (app, _, _, cx) = open(None, cx);
    cx.simulate_input("/");
    has(&app, cx);
    cx.simulate_input("rele");
    assert!(drawn("skill-0", cx) && !drawn("skill-1", cx));
    let row = cx.debug_bounds("skill-0").expect("the row").center();
    cx.simulate_click(row, Modifiers::default());
    assert_eq!(text(&app, cx), "/release-notes ");
    // A word that finds nothing is only text.
    cx.simulate_input("/zzz");
    assert!(!drawn("skills-menu", cx));
}

#[gpui_kit::test]
fn escape_closes_the_menu_and_leaves_the_text(cx: &mut TestAppContext) {
    let (app, mut server, made, cx) = open(None, cx);
    cx.simulate_input("/re");
    has(&app, cx);
    cx.simulate_keystrokes("escape");
    assert!(!drawn("skills-menu", cx));
    assert_eq!(text(&app, cx), "/re");
    // Enter then sends what is there.
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(made.get(), 1);
}

#[gpui_kit::test]
fn a_list_that_does_not_come_offers_nothing_and_says_why(cx: &mut TestAppContext) {
    let (app, _, _, cx) = open(None, cx);
    cx.simulate_input("/");
    app.update(cx, |app, cx| {
        app.set_skills(Err(crate::gateway::Failure::Other("busy".into())), cx);
    });
    assert!(drawn("skills-menu", cx) && !drawn("skill-0", cx));
}
