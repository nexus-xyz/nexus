//! Headless, end to end: a page's comments in the Artifacts tab, from a click to Gateway's call. In a narrow Workbench
//! the rail is a drawer over the page; a click in its field gives the field the keys, not the page under it, and
//! Comment posts what was typed.
use super::super::Workspace;
use super::super::navigation::test_backend::BackendProbe;
use super::retry_tests::{FRESH, draw, open, workspace};
use crate::gateway::Verb;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};

/// The page's comments path, as the rail calls it.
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

/// Whether the rail's field has the keys, and whether the page has them.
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

// Quarantine owner: GitHub goerll. Expires 2026-12-11.
// Failed: https://github.com/nexus-xyz/nexus/actions/runs/47237533350 (Windows),
// https://github.com/nexus-xyz/nexus/actions/runs/47250466816 (macOS)
#[gpui_kit::test]
#[cfg_attr(
    any(windows, target_os = "macos"),
    ignore = "Flaky: Comment posted nothing on Windows and macOS CI; 65 runs pass on Linux"
)]
fn the_drawer_over_the_page_takes_the_click_and_posts_the_comment(cx: &mut TestAppContext) {
    let backend = gateway(json!([]));
    let (workspace, cx) = workspace(cx, &backend);
    cx.simulate_resize(size(px(1000.), px(760.)));
    open(&workspace, FRESH, cx);
    workspace.update(cx, |workspace, cx| workspace.toggle_page_comments(cx));
    draw(cx);
    assert!(
        cx.debug_bounds("page-comments-drawer").is_some(),
        "a narrow Workbench shows the comments as a drawer over the page"
    );

    let field = cx
        .debug_bounds("page-comments-field")
        .expect("the drawer has its field");
    cx.simulate_click(field.center(), Modifiers::none());
    draw(cx);
    assert_eq!(
        keys(&workspace, cx),
        (true, false),
        "the click is the drawer's: its field has the keys, the page under it does not"
    );

    cx.simulate_input("Looks good");
    let send = cx.debug_bounds("page-comment-send").expect("the field has Comment");
    cx.simulate_click(send.center(), Modifiers::none());
    draw(cx);
    assert_eq!(posted(&backend), vec![json!({ "body": "Looks good", "version": 1 })]);
}
