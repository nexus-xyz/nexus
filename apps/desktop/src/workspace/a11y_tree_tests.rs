//! The accessibility tree names the sidebar's rows, the Inbox page and the account menu, so a screen reader and the
//! QA driver can find them.

use super::navigation::test_backend::BackendProbe;
use super::{Auth, Workspace};
use crate::gateway::Account;
use crate::workspace::View;
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// A signed-in Workspace on a fixture backend, so no request leaves the test's own thread and the account switcher draws.
fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let backend = BackendProbe::new();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(backend.clone()),
            events,
            arrivals,
            false,
            crate::workspace::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.code_scope = Some(format!("{}|org-a", backend.url));
        workspace.journal.place_sink = Some(Rc::new(RefCell::new(vec![])));
        let account = Account::from_json(&json!({
            "tenant": {"id": "org-a", "slug": "org-a", "name": "Acme", "kind": "company"},
            "user": {"id": "reader", "personId": "reader", "name": "R", "email": "reader@example.test"},
            "role": "member",
            "permissions": [],
        }))
        .expect("account wire fixture");
        workspace.accept_navigation_identity(&account, cx);
        workspace.org_scope.put_account(Some(account), cx);
        workspace
    });
    cx.run_until_parked();
    (workspace, cx)
}

/// Every `(role, label)` the last frame's tree holds.
fn named_nodes(cx: &mut VisualTestContext) -> Vec<(String, String)> {
    cx.update(|window, cx| {
        window.force_a11y_active();
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
    let text = cx
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .expect("a tree after a frame");
    let mut found = Vec::new();
    collect(&serde_json::from_str(&text).expect("the tree is JSON"), &mut found);
    found
}

fn collect(value: &Value, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            if let Some(aria) = map.get("aria") {
                let text = |key: &str| aria.get(key).and_then(Value::as_str).map(str::to_owned);
                if let (Some(role), Some(label)) = (text("role"), text("label")) {
                    found.push((role, label));
                }
            }
            map.values().for_each(|inner| collect(inner, found));
        }
        Value::Array(items) => items.iter().for_each(|inner| collect(inner, found)),
        _ => {}
    }
}

fn has(found: &[(String, String)], role: &str, label: &str) -> bool {
    found.iter().any(|(r, l)| r == role && l == label)
}

#[gpui_kit::test]
fn the_sidebar_rows_and_the_inbox_page_have_named_nodes(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    workspace.update(cx, |workspace, cx| workspace.set_view(View::Inbox, cx));
    let found = named_nodes(cx);
    assert!(has(&found, "Button", "Search"), "the Search row: {found:?}");
    assert!(has(&found, "Region", "Inbox"), "the Inbox page: {found:?}");
}

#[gpui_kit::test]
fn the_open_account_menu_has_a_named_node(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    assert!(
        has(&named_nodes(cx), "Button", "Switch account"),
        "the switcher's button"
    );
    workspace.update(cx, |workspace, cx| workspace.toggle_org_menu(cx));
    let found = named_nodes(cx);
    assert!(has(&found, "Menu", "Your accounts"), "the account menu: {found:?}");
}
