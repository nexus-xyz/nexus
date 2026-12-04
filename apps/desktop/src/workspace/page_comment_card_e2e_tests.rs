//! Headless, end to end: the comment card over the page, as Claude comments on an artifact in place. The canvas's
//! messages arrive as the page sends them (a DevTools binding call); clicks and keys are the person's.
use super::super::Workspace;
use super::super::navigation::test_backend::BackendProbe;
use super::CardOn;
use super::Content;
use super::comments_e2e_tests::{comments_path, gateway, posted};
use super::retry_tests::{FRESH, draw, open, workspace};
use crate::gateway::Verb;
use crate::web::WebEvent;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

/// The pin the canvas placed on L1's Hero.
pub(super) fn pin() -> Value {
    json!({ "board": "L1", "x": 4, "y": 5, "layer": "Hero" })
}

/// Thread `pcm_1`, pinned on L1's Hero, as Gateway sends it.
pub(super) fn pinned_thread() -> Value {
    json!({
        "id": "pcm_1", "body": "The header is too tall.", "author": "Ana Ruiz", "mine": true,
        "pin": pin(), "version": 1, "createdAt": "2026-12-03T10:00:00Z"
    })
}

/// Gateway now answers `verb` on `path` with `answer`.
pub(super) fn answer(backend: &BackendProbe, verb: Verb, path: String, answer: Value) {
    let mut answers = backend.answers.lock().unwrap();
    answers.retain(|(on, at, _)| !(*on == verb && *at == path));
    answers.push((verb, path, answer));
}

/// The page sends `message` to the app, as its canvas or doc script does.
pub(super) fn page_says(workspace: &Entity<Workspace>, message: Value, cx: &mut VisualTestContext) {
    let view = workspace.read_with(cx, |workspace, _| match &workspace.page.as_ref().unwrap().content {
        Content::Web(view) => view.clone(),
        _ => panic!("the page shows"),
    });
    let event = json!({
        "method": "Runtime.bindingCalled",
        "params": { "name": "__nexusPageMessage", "payload": message.to_string(), "executionContextId": 1 },
    });
    view.update(cx, |_, cx| cx.emit(WebEvent::Cdp(event.to_string())));
    draw(cx);
}

/// What the open card shows, and whether its field has the keys.
pub(super) fn card(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<(CardOn, bool)> {
    workspace.update_in(cx, |workspace, window, cx| {
        let (card, _) = workspace.page.as_ref()?.card.as_ref()?;
        let card = card.read(cx);
        Some((card.on().clone(), card.field_focused(window, cx)))
    })
}

fn comments_shown(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| workspace.page.as_ref().unwrap().comments_shown)
}

pub(super) fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} shows"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

#[gpui_kit::test]
fn a_pin_opens_the_card_where_it_was_placed_and_the_new_thread_shows_in_it(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([]));
    let (workspace, cx) = workspace(cx, &backend);
    open(&workspace, FRESH, cx);

    page_says(
        &workspace,
        json!({ "nexusDesign": 1, "type": "pin", "pin": pin(), "name": "Home", "point": [220, 160] }),
        cx,
    );
    assert_eq!(
        card(&workspace, cx),
        Some((CardOn::Draft, true)),
        "the card opens on the new pin, ready to type"
    );
    assert!(
        !comments_shown(&workspace, cx),
        "the rail stays closed: the comment is written in place"
    );
    let at = cx.debug_bounds("page-comment-card").expect("the card shows");
    assert!(cx.debug_bounds("page-comment-card-thread").is_none());

    cx.simulate_input("The header is too tall.");
    answer(&backend, Verb::Post, comments_path(), pinned_thread());
    answer(
        &backend,
        Verb::Get,
        comments_path(),
        json!({ "comments": [pinned_thread()], "owner": true }),
    );
    click("page-comment-card-send", cx);
    assert_eq!(
        posted(&backend),
        vec![json!({ "body": "The header is too tall.", "version": 1, "pin": pin() })]
    );
    assert_eq!(
        card(&workspace, cx).map(|(on, _)| on),
        Some(CardOn::Thread("pcm_1".into())),
        "the card now shows the thread it started"
    );
    assert!(cx.debug_bounds("page-comment-card-thread").is_some());
    assert_eq!(
        cx.debug_bounds("page-comment-card").map(|bounds| bounds.origin),
        Some(at.origin),
        "in the same place"
    );
}

#[gpui_kit::test]
fn a_pin_clicked_opens_its_thread_to_reply_and_resolve(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([pinned_thread()]));
    let (workspace, cx) = workspace(cx, &backend);
    open(&workspace, FRESH, cx);

    page_says(
        &workspace,
        json!({ "nexusDesign": 1, "type": "pin-open", "id": "pcm_1", "point": [240, 180] }),
        cx,
    );
    assert_eq!(card(&workspace, cx), Some((CardOn::Thread("pcm_1".into()), true)));
    assert!(cx.debug_bounds("page-comment-card-thread").is_some());

    cx.simulate_input("Fixed in v2.");
    click("page-comment-card-send", cx);
    assert_eq!(
        posted(&backend),
        vec![json!({ "body": "Fixed in v2.", "threadId": "pcm_1" })]
    );

    click("page-comment-card-resolve", cx);
    let resolved = backend
        .sent
        .lock()
        .unwrap()
        .iter()
        .find(|(verb, _, _)| *verb == Verb::Patch)
        .cloned();
    assert_eq!(
        resolved,
        Some((
            Verb::Patch,
            nexus_client::page_comments::comment("pag_1", "pcm_1"),
            Some(json!({ "resolved": true }))
        ))
    );
}

#[gpui_kit::test]
fn escape_closes_a_new_comment_and_drops_its_pin(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([]));
    let (workspace, cx) = workspace(cx, &backend);
    open(&workspace, FRESH, cx);
    page_says(
        &workspace,
        json!({ "nexusDesign": 1, "type": "pin", "pin": pin(), "point": [220, 160] }),
        cx,
    );
    assert!(card(&workspace, cx).is_some());

    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(card(&workspace, cx), None);
    let anchored = workspace.read_with(cx, |workspace, cx| {
        let (rail, _) = workspace.page.as_ref().unwrap().comments.as_ref().unwrap();
        rail.read(cx).anchor().is_some()
    });
    assert!(!anchored, "the pin being placed goes with the card");
    assert!(posted(&backend).is_empty());
}

#[gpui_kit::test]
fn a_page_that_sends_no_point_opens_the_rail_as_before(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([pinned_thread()]));
    let (workspace, cx) = workspace(cx, &backend);
    open(&workspace, FRESH, cx);
    page_says(
        &workspace,
        json!({ "nexusDesign": 1, "type": "pin-open", "id": "pcm_1" }),
        cx,
    );
    assert_eq!(card(&workspace, cx), None);
    assert!(comments_shown(&workspace, cx));
}
