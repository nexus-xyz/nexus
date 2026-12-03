//! Headless, end to end: a page's comments in the Artifacts tab, from a click to Gateway's call. In a narrow Workbench
//! the rail is a drawer over the page; a click in its field gives the field the keys, not the page under it, and
//! Comment posts what was typed.
use super::super::Workspace;
use super::super::navigation::test_backend::BackendProbe;
use super::retry_tests::{FRESH, draw, open, workspace};
use crate::gateway::Verb;
use futures::future::{Either, select};
use gpui_kit::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use std::time::Duration;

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

#[gpui_kit::test]
async fn the_drawer_over_the_page_takes_the_click_and_posts_the_comment(cx: &mut TestAppContext) {
    let backend = gateway(json!([]));
    let recorded = backend.watch_request(Verb::Post, comments_path());
    let (workspace, cx) = workspace(cx, &backend);
    cx.simulate_resize(size(px(1000.), px(760.)));
    draw(cx);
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
    // Opening the page slides the Workbench back into view after the resize.
    // Keep the press across the frame that settles the slide.
    cx.simulate_mouse_down(send.center(), MouseButton::Left, Modifiers::none());
    cx.executor().advance_clock(crate::motion::PANEL);
    draw(cx);
    cx.simulate_mouse_up(send.center(), MouseButton::Left, Modifiers::none());
    let timeout = cx.executor().timer(Duration::from_secs(1));
    match select(recorded, timeout).await {
        Either::Left((result, _)) => result.expect("the fake Gateway records the comment POST"),
        Either::Right(_) => panic!("the fake Gateway did not record a comment POST"),
    }
    assert_eq!(posted(&backend), vec![json!({ "body": "Looks good", "version": 1 })]);
}
