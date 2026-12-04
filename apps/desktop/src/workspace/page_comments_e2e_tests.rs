//! Headless, end to end: a page's comments in the Artifacts tab, from a click to Gateway's call. The list is one
//! popover over the page, the same in a narrow Workbench and in full view; a click in its field gives the field the
//! keys, not the page under it, and Comment posts what was typed. Its filter's Show resolved lists resolved threads.
use super::super::Workspace;
use super::super::navigation::test_backend::BackendProbe;
use super::retry_tests::{FRESH, draw, open, workspace};
use crate::gateway::Verb;
use gpui_kit::{Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};

/// The page's comments path, as the list calls it.
pub(super) fn comments_path() -> String {
    nexus_client::page_comments::list("pag_1")
}

/// A Gateway whose page `pag_1` has `comments`, and is yours.
pub(super) fn gateway(comments: Value) -> BackendProbe {
    let backend = BackendProbe::new();
    backend.answers.lock().unwrap().push((
        Verb::Get,
        comments_path(),
        json!({ "comments": comments, "owner": true }),
    ));
    backend
}

/// The bodies of the comments posted, in order.
pub(super) fn posted(backend: &BackendProbe) -> Vec<Value> {
    backend
        .sent
        .lock()
        .unwrap()
        .iter()
        .filter(|(verb, path, _)| *verb == Verb::Post && *path == comments_path())
        .filter_map(|(_, _, body)| body.clone())
        .collect()
}

/// Whether the list's field has the keys, and whether the page has them.
fn keys(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (bool, bool) {
    workspace.update_in(cx, |workspace, window, cx| {
        let rail = workspace
            .page
            .as_ref()
            .and_then(|panel| panel.comments.as_ref())
            .map(|(rail, _)| rail.clone())
            .expect("the page has comments");
        (
            rail.read(cx).field_focused(window, cx),
            workspace.page_focused(window, cx),
        )
    })
}

/// The list's bounds, its gap to the window's right edge, and its gap under the page header (measured from the
/// header's Comments button, which sits in it the same way in both widths; the Workbench's own tab strip above the
/// header comes and goes with full view).
fn list(cx: &mut VisualTestContext) -> (Bounds<Pixels>, Pixels, Pixels) {
    let bounds = cx.debug_bounds("page-comments-list").expect("the comments list shows");
    let button = cx
        .debug_bounds("page-comments")
        .expect("the header has the Comments button");
    let window = cx.update(|window, _| window.viewport_size());
    (bounds, window.width - bounds.right(), bounds.top() - button.bottom())
}

/// Click in the list's field, type `text` and click its arrow.
fn comment(text: &str, cx: &mut VisualTestContext) {
    let field = cx.debug_bounds("page-comments-field").expect("the list has its field");
    cx.simulate_click(field.center(), Modifiers::none());
    draw(cx);
    cx.simulate_input(text);
    draw(cx);
    let send = cx.debug_bounds("page-comments-send").expect("the field has its arrow");
    cx.simulate_click(send.center(), Modifiers::none());
    draw(cx);
}

#[gpui_kit::test]
fn the_list_is_the_same_popover_narrow_and_in_full_view(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([]));
    let (workspace, cx) = workspace(cx, &backend);
    cx.simulate_resize(size(px(1000.), px(760.)));
    open(&workspace, FRESH, cx);
    workspace.update(cx, |workspace, cx| workspace.toggle_page_comments(cx));
    draw(cx);
    let (narrow, narrow_gap, narrow_below) = list(cx);
    assert_eq!(narrow.size.width, px(300.), "the list is the card's width");
    assert!(cx.debug_bounds("page-comments-drawer").is_none(), "no drawer any more");

    // The click is the list's: its field has the keys, the page under it does not.
    let field = cx.debug_bounds("page-comments-field").expect("the list has its field");
    cx.simulate_click(field.center(), Modifiers::none());
    draw(cx);
    assert_eq!(keys(&workspace, cx), (true, false));
    comment("Looks good", cx);
    assert_eq!(posted(&backend), vec![json!({ "body": "Looks good", "version": 1 })]);

    // A wide window in full view: the page has all of it, and the list is the same popover in the same place.
    cx.simulate_resize(size(px(1400.), px(760.)));
    workspace.update_in(cx, |workspace, window, cx| workspace.toggle_page_full_view(window, cx));
    draw(cx);
    let (full, full_gap, full_below) = list(cx);
    assert_eq!(full.size.width, narrow.size.width, "same width");
    assert_eq!(full_below, narrow_below, "same distance under the header");
    // Within a pixel: the narrow pane's edge can fall on a half pixel.
    assert!(
        (f32::from(full_gap) - f32::from(narrow_gap)).abs() < 1.,
        "same distance from the right edge: {full_gap:?} narrow, {narrow_gap:?} in full view"
    );
    assert!(full.left() > narrow.left(), "only the page got wider");
    assert!(cx.debug_bounds("page-comments-drawer").is_none());

    comment("Ship it", cx);
    assert_eq!(
        posted(&backend),
        vec![
            json!({ "body": "Looks good", "version": 1 }),
            json!({ "body": "Ship it", "version": 1 }),
        ]
    );
}

#[gpui_kit::test]
fn a_comment_click_survives_the_workbench_slide(cx: &mut TestAppContext) {
    let backend = gateway(json!([]));
    let (workspace, cx) = workspace(cx, &backend);
    cx.simulate_resize(size(px(1000.), px(760.)));
    workspace.update_in(cx, |workspace, window, cx| workspace.close_side_drawer(window, cx));
    draw(cx);
    cx.executor().advance_clock(crate::motion::PANEL);
    draw(cx);
    assert!(cx.debug_bounds("side-pane").is_none());

    open(&workspace, FRESH, cx);
    workspace.update(cx, |workspace, cx| workspace.toggle_page_comments(cx));
    let before_press = crate::motion::PANEL / 3;
    cx.executor().advance_clock(before_press);
    draw(cx);
    let field = cx.debug_bounds("page-comments-field").expect("the list has its field");
    cx.simulate_click(field.center(), Modifiers::none());
    draw(cx);
    cx.simulate_input("Looks good");
    draw(cx);

    let slide_end = cx.debug_bounds("side-pane").expect("the pane is sliding").right();
    let send = cx.debug_bounds("page-comments-send").expect("the field has its arrow");
    cx.simulate_mouse_down(send.center(), MouseButton::Left, Modifiers::none());
    assert!(posted(&backend).is_empty());

    cx.executor().advance_clock(crate::motion::PANEL - before_press);
    draw(cx);
    let settled = cx.debug_bounds("side-pane").expect("the pane settled");
    assert!(settled.right() < slide_end, "the drawer slides left as it settles");
    let send_at_rest = cx.debug_bounds("page-comments-send").expect("the arrow stays visible");
    assert!(send_at_rest.contains(&send.center()));
    cx.simulate_mouse_up(send.center(), MouseButton::Left, Modifiers::none());
    draw(cx);
    assert_eq!(posted(&backend), vec![json!({ "body": "Looks good", "version": 1 })]);
}

// Quarantine owner: GitHub Rfluid. Expires 2026-12-11.
// Failed: https://github.com/nexus-xyz/nexus/actions/runs/47326198197 (Windows)
#[gpui_kit::test]
#[cfg_attr(
    windows,
    ignore = "On Windows CI, down and enter in the filter menu leave Show resolved unchecked; passes on Linux"
)]
fn show_resolved_lists_the_resolved_threads(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let backend = gateway(json!([
        { "id": "pcm_1", "body": "Darker header.", "author": "Ana Ruiz", "createdAt": "2026-12-03T10:00:00Z" },
        { "id": "pcm_2", "body": "Typo in the title.", "author": "Ana Ruiz", "createdAt": "2026-12-03T09:00:00Z",
          "resolvedAt": "2026-12-03T11:00:00Z" },
    ]));
    let (workspace, cx) = workspace(cx, &backend);
    cx.simulate_resize(size(px(1000.), px(760.)));
    open(&workspace, FRESH, cx);
    workspace.update(cx, |workspace, cx| workspace.toggle_page_comments(cx));
    draw(cx);
    assert!(cx.debug_bounds("page-thread-pcm_1").is_some());
    assert!(
        cx.debug_bounds("page-thread-pcm_2").is_none(),
        "Show resolved is off by default"
    );

    // The filter's menu: its one check, Show resolved.
    let filter = cx
        .debug_bounds("page-comments-filter")
        .expect("the head has the filter");
    cx.simulate_click(filter.center(), Modifiers::none());
    draw(cx);
    cx.simulate_keystrokes("down enter");
    draw(cx);
    let shows = workspace.read_with(cx, |workspace, cx| {
        let (rail, _) = workspace.page.as_ref().unwrap().comments.as_ref().unwrap();
        rail.read(cx).shows_resolved()
    });
    assert!(shows, "Show resolved is checked");
    assert!(cx.debug_bounds("page-thread-pcm_1").is_some());
    assert!(
        cx.debug_bounds("page-thread-pcm_2").is_some(),
        "the resolved thread is listed"
    );
}
