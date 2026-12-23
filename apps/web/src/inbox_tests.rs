//! The Inbox in the app's window: its row and count, its address, what a mark sends, and where a row leads. The rules
//! for the rows and pages have their own tests (`nexus-desktop-inbox`).

use std::cell::RefCell;

use gpui_kit::Modifiers;
use nexus_client_core::http::Bytes;
use nexus_client_core::{Exchange, Method};

use super::*;
use crate::gateway::Caller;
use crate::inbox::Inbox;

/// A Gateway with these notifications.
#[derive(Default)]
struct Notices {
    items: Vec<Value>,
    /// Gateway refuses each request with this status.
    refuses: Option<u16>,
    /// Gateway refuses each mark.
    refuses_marks: bool,
    /// The requests, in order.
    log: Vec<String>,
}

type Shared = Rc<RefCell<Notices>>;

fn notice(id: &str, kind: &str, read: bool) -> Value {
    json!({
        "id": id, "kind": kind, "group": "usage_and_billing", "subjectText": format!("About {id}"),
        "subject": {"type": "organization", "id": "ten_acme"}, "sources": [], "count": 1,
        "readAt": read.then_some("2026-12-23T08:00:00Z"), "updatedAt": "2026-12-23T08:00:00Z",
    })
}

impl Notices {
    fn answer(&mut self, method: &Method, path: &str) -> (u16, Value) {
        self.log.push(format!("{method} {path}"));
        if let Some(status) = self.refuses {
            return (
                status,
                json!({"error": {"message": "No inbox here", "code": "not_found"}}),
            );
        }
        if method == Method::GET {
            let unread = path.contains("unread=true");
            let items: Vec<_> = self
                .items
                .iter()
                .filter(|item| !unread || item["readAt"].is_null())
                .collect();
            return (200, json!({ "items": items }));
        }
        if self.refuses_marks {
            return (500, json!({"error": {"message": "Not now", "code": "internal"}}));
        }
        let mut parts = path.trim_start_matches("/v1/notifications/").split('/');
        let (id, mark) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let Some(at) = self.items.iter().position(|item| item["id"] == id) else {
            return (404, json!({"error": {"message": "No such item", "code": "not_found"}}));
        };
        self.items[at]["readAt"] = json!("2026-12-23T08:01:00Z");
        let item = self.items[at].clone();
        if mark == "done" {
            self.items.remove(at);
        }
        (200, item)
    }

    fn asked(&self, request: &str) -> usize {
        self.log.iter().filter(|one| *one == request).count()
    }
}

fn serve(app: &Entity<NexusWeb>, notices: Notices, cx: &mut VisualTestContext) -> Shared {
    let shared = Rc::new(RefCell::new(notices));
    let gateway = Rc::clone(&shared);
    let caller = Caller::new(move |method, path, _| {
        let (status, body) = gateway.borrow_mut().answer(&method, &path);
        let body = Bytes::from(body.to_string());
        futures::future::ready(Ok(Exchange {
            status,
            headers: Vec::new(),
            body,
        }))
        .boxed_local()
    });
    app.update(cx, |app, cx| {
        app.inbox = Inbox::served_by(caller);
        app.watch_inbox(cx);
    });
    settle(cx);
    shared
}

/// Two things that are unread and one that is read.
fn three() -> Notices {
    let items = vec![
        notice("n_budget", "usage.hard_stop_reached", false),
        notice("n_note", "usage.note", false),
        notice("n_old", "usage.note", true),
    ];
    Notices {
        items,
        ..Notices::default()
    }
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    draw(cx);
}

fn later(time: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    settle(cx);
}

fn press(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

fn address(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| app.route_path().expect("an address"))
}

fn titles(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, _| {
        app.inbox.spoken().into_iter().map(|(_, title)| title).collect()
    })
}

fn unread(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> usize {
    use nexus_desktop_inbox::view::InboxHost as _;
    app.update(cx, |app, _| app.inbox_state().unread)
}

fn act<R>(
    app: &Entity<NexusWeb>,
    cx: &mut VisualTestContext,
    act: impl FnOnce(&mut NexusWeb, &mut gpui_kit::Window, &mut gpui_kit::Context<NexusWeb>) -> R,
) -> R {
    let done = cx.update(|window, cx| app.update(cx, |app, cx| act(app, window, cx)));
    settle(cx);
    done
}

/// Opens the row about `title`.
fn open_row(app: &Entity<NexusWeb>, title: &str, cx: &mut VisualTestContext) {
    use nexus_desktop_inbox::rules::{Filter, entries, entry};
    use nexus_desktop_inbox::view::InboxHost as _;
    act(app, cx, |app, window, cx| {
        let rows = entries(app.inbox_state().items.iter().map(entry), Filter::All);
        let row = rows.iter().find(|row| row.title == title).expect("the row");
        app.open_entry(row, window, cx);
    });
}

#[gpui_kit::test]
fn the_row_opens_the_inbox_over_the_chat(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    assert!(cx.debug_bounds("inbox").is_none(), "nobody reads notifications here");
    let gateway = serve(&app, three(), cx);
    assert_eq!(unread(&app, cx), 2);
    assert_eq!(
        gateway.borrow().log,
        ["GET /v1/notifications?unread=true"],
        "a closed Inbox reads its count alone"
    );
    press("inbox", cx);
    assert_eq!(address(&app, cx), "/acme/notifications");
    assert_eq!(titles(&app, cx), ["About n_budget", "About n_note", "About n_old"]);
    act(&app, cx, |app, _, cx| app.open_chat("cs_1".into(), cx));
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    app.read_with(cx, |app, _| assert!(!app.inbox.open));
}

#[gpui_kit::test]
fn an_address_opens_it_and_another_page_takes_its_place(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(&app, three(), cx);
    let inbox = Route {
        inbox: true,
        ..Route::default()
    };
    act(&app, cx, |app, _, cx| app.show(inbox, cx));
    assert_eq!(titles(&app, cx).len(), 3);
    act(&app, cx, |app, _, cx| app.want_channels(cx));
    app.read_with(cx, |app, _| assert!(!app.inbox.open));
}

#[gpui_kit::test]
fn settings_open_over_the_inbox_and_lead_back_to_it(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(&app, three(), cx);
    app.update(cx, |app, cx| app.open_inbox(cx));
    settle(cx);
    app.update(cx, |app, cx| app.open_settings(cx));
    settle(cx);
    assert_eq!(address(&app, cx), "/acme/settings/preferences");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(address(&app, cx), "/acme/notifications");
    assert_eq!(titles(&app, cx).len(), 3, "the rows are on screen again");

    // The Inbox's own address takes the place of Settings.
    app.update(cx, |app, cx| app.open_settings(cx));
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/notifications"), cx));
    settle(cx);
    assert_eq!(address(&app, cx), "/acme/notifications");
}

#[gpui_kit::test]
fn it_reads_again_as_time_goes(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let gateway = serve(&app, three(), cx);
    gateway.borrow_mut().items.push(notice("n_new", "usage.note", false));
    later(Duration::from_secs(30), cx);
    assert_eq!(unread(&app, cx), 2, "a closed Inbox reads once a minute");
    for _ in 0..7 {
        later(Duration::from_secs(5), cx);
    }
    assert_eq!(unread(&app, cx), 3);
    assert_eq!(gateway.borrow().asked("GET /v1/notifications"), 0);
    press("inbox", cx);
    gateway.borrow_mut().items.push(notice("n_newer", "usage.note", false));
    later(Duration::from_secs(5), cx);
    assert!(
        titles(&app, cx).contains(&"About n_newer".to_string()),
        "an open one reads each five seconds"
    );
}

#[gpui_kit::test]
fn a_mark_shows_at_once_and_goes_to_gateway(cx: &mut TestAppContext) {
    use nexus_desktop_inbox::rules::Mark;
    use nexus_desktop_inbox::view::InboxHost as _;
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let gateway = serve(&app, three(), cx);
    press("inbox", cx);
    app.update(cx, |app, cx| {
        app.mark_entry("n_note", true, Mark::Done, cx);
        assert_eq!(app.inbox_state().unread, 1);
        assert_eq!(app.inbox.spoken().len(), 2);
    });
    settle(cx);
    assert_eq!(gateway.borrow().asked("POST /v1/notifications/n_note/done"), 1);
    assert_eq!(titles(&app, cx), ["About n_budget", "About n_old"]);
    act(&app, cx, |app, _, cx| app.read_inbox(cx));
    assert_eq!(gateway.borrow().asked("POST /v1/notifications/n_budget/read"), 1);
    assert_eq!(
        gateway.borrow().asked("POST /v1/notifications/n_old/read"),
        0,
        "it was read before"
    );
    assert_eq!(unread(&app, cx), 0);
}

#[gpui_kit::test]
fn a_mark_that_gateway_refuses_comes_back_with_the_reason(cx: &mut TestAppContext) {
    use nexus_desktop_inbox::rules::Mark;
    use nexus_desktop_inbox::view::InboxHost as _;
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(
        &app,
        Notices {
            refuses_marks: true,
            ..three()
        },
        cx,
    );
    press("inbox", cx);
    act(&app, cx, |app, _, cx| app.mark_entry("n_note", true, Mark::Done, cx));
    assert_eq!(titles(&app, cx).len(), 3, "the item is still there");
    assert_eq!(unread(&app, cx), 2);
    let note = app.update(cx, |app, _| app.inbox_state().note.clone());
    assert!(note.is_some_and(|note| note.contains("Not now")));
}

#[gpui_kit::test]
fn a_row_opens_its_page_after_its_mark(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let gateway = serve(&app, three(), cx);
    press("inbox", cx);
    // Nothing to open: the row only becomes read.
    open_row(&app, "About n_note", cx);
    app.read_with(cx, |app, _| assert_eq!(app.went_to, None));
    assert_eq!(gateway.borrow().asked("POST /v1/notifications/n_note/read"), 1);
    open_row(&app, "About n_budget", cx);
    assert_eq!(gateway.borrow().asked("POST /v1/notifications/n_budget/read"), 1);
    app.read_with(cx, |app, _| {
        let page = app.went_to.as_deref().expect("it opens a page");
        assert!(page.ends_with("/app/acme/spend"), "got {page}");
    });
}

#[gpui_kit::test]
fn a_gateway_with_no_inbox_has_no_row(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let refused = Notices {
        refuses: Some(404),
        ..Notices::default()
    };
    let gateway = serve(&app, refused, cx);
    assert!(cx.debug_bounds("inbox").is_none());
    later(Duration::from_secs(300), cx);
    assert_eq!(gateway.borrow().log.len(), 1, "it does not ask again and again");
    // An address still opens the page, which says why it is empty.
    let inbox = Route {
        inbox: true,
        ..Route::default()
    };
    act(&app, cx, |app, _, cx| app.show(inbox, cx));
    assert!(cx.debug_bounds("inbox").is_some());
}
