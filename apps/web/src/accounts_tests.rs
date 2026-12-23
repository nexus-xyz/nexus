//! The account switcher (`accounts.rs`): what it lists, where a pick goes, and how it closes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use core::prelude::v1::test;
use futures::FutureExt as _;
use futures::channel::oneshot;
use gpui_kit::*;
use nexus_desktop_sidebar::org_menu::OrgMenu;
use serde_json::{Value, json};

use crate::app::NexusWeb;
use crate::gateway::{Failure, Session};
use crate::route::Route;

type Answer = Result<Value, Failure>;

fn orgs() -> Value {
    json!({ "orgs": [
        { "id": "t1", "slug": "acme", "name": "Acme", "kind": "company", "role": "admin", "current": true,
          "imageUrl": "https://logos.test/acme.png" },
        { "id": "t2", "slug": "beta-labs", "name": "Beta", "kind": "company", "role": "member" },
        { "id": "p", "slug": "ada", "name": "Ada", "kind": "personal" },
    ]})
}

/// The app signed in to Acme, whose switcher reads `answer`. The counter says how often it read.
fn signed_in(answer: Answer, cx: &mut TestAppContext) -> (Entity<NexusWeb>, Rc<Cell<u32>>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::composer::bind_keys(cx);
    });
    let mut app = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| NexusWeb::new(window, cx));
        app = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let app = app.expect("the window made the app");
    let reads = Rc::new(Cell::new(0));
    let count = Rc::clone(&reads);
    app.update(cx, |app, cx| {
        let session: Session =
            serde_json::from_value(json!({"token": "t", "tenant": {"name": "Acme", "slug": "acme"}}))
                .expect("a session");
        app.asked(Ok(session), &Route::default(), cx);
        app.read_orgs = Some(Rc::new(move || {
            count.set(count.get() + 1);
            futures::future::ready(answer.clone()).boxed_local()
        }));
        cx.notify();
    });
    draw(cx);
    (app, reads, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn press(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
}

fn went_to(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| app.went_to.clone())
}

fn is_open(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> bool {
    app.read_with(cx, |app, _| app.shell.org_menu.is_some())
}

#[gpui_kit::test]
fn a_pick_goes_to_the_other_accounts_address(cx: &mut TestAppContext) {
    let (app, reads, cx) = signed_in(Ok(orgs()), cx);
    press("org", cx);
    app.read_with(cx, |app, _| {
        let Some(OrgMenu::Ready(orgs)) = &app.shell.org_menu else {
            panic!("the accounts are not listed")
        };
        let rows: Vec<_> = orgs
            .iter()
            .map(|org| (org.segment(), org.meta(), org.current))
            .collect();
        assert_eq!(
            rows,
            [
                ("ada", "Just you".to_string(), false),
                ("acme", "acme · admin".to_string(), true),
                ("beta-labs", "beta-labs · member".to_string(), false),
            ]
        );
        assert!(orgs.iter().all(|org| org.logo.is_none()));
    });
    // The account on screen: the menu closes, and the page stays.
    press("org-row-1", cx);
    assert!(!is_open(&app, cx));
    assert_eq!(went_to(&app, cx), None);
    press("org", cx);
    press("org-row-2", cx);
    assert_eq!(went_to(&app, cx).as_deref(), Some("/beta-labs"));
    assert!(!is_open(&app, cx));
    assert_eq!(reads.get(), 2, "each opening reads the accounts again");
}

#[gpui_kit::test]
fn the_rows_at_the_foot_open_the_page_that_does_both(cx: &mut TestAppContext) {
    for row in ["org-new", "org-join"] {
        let mut cx = cx.clone();
        let (app, _, cx) = signed_in(Ok(orgs()), &mut cx);
        press("org", cx);
        press(row, cx);
        let target = went_to(&app, cx).expect("it opens a page");
        assert!(target.ends_with("/app/select-org"), "{target}");
    }
}

#[gpui_kit::test]
fn a_number_picks_an_account_and_is_not_typed(cx: &mut TestAppContext) {
    let (app, _, cx) = signed_in(Ok(orgs()), cx);
    app.update_in(cx, |app, window, cx| {
        app.composer.update(cx, |field, cx| field.focus(window, cx))
    });
    let typed = |cx: &mut VisualTestContext| app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    cx.simulate_input("3");
    assert_eq!(typed(cx), "3", "with the menu closed it is text");
    cx.simulate_keystrokes("ctrl-alt-o");
    draw(cx);
    assert!(is_open(&app, cx));
    cx.simulate_keystrokes("9");
    draw(cx);
    assert_eq!(went_to(&app, cx), None, "there is no ninth account");
    cx.simulate_keystrokes("1");
    draw(cx);
    assert_eq!(went_to(&app, cx).as_deref(), Some("/ada"));
    assert!(!typed(cx).contains('1'));
}

#[gpui_kit::test]
fn it_closes_as_the_other_menus_do_and_only_one_is_open(cx: &mut TestAppContext) {
    let (app, _, cx) = signed_in(Ok(orgs()), cx);
    for close in ["elsewhere", "its own row", "escape", "its keys"] {
        press("org", cx);
        assert!(is_open(&app, cx), "a press opens it");
        match close {
            "elsewhere" => press("greeting", cx),
            "its own row" => press("org", cx),
            "escape" => cx.simulate_keystrokes("escape"),
            _ => cx.simulate_keystrokes("ctrl-alt-o"),
        }
        draw(cx);
        assert!(!is_open(&app, cx), "{close} closes it");
    }
    app.update(cx, |app, _| app.shell.person_menu = true);
    cx.simulate_keystrokes("ctrl-alt-o");
    draw(cx);
    assert!(is_open(&app, cx));
    assert!(!app.read_with(cx, |app, _| app.shell.person_menu));
}

#[gpui_kit::test]
fn a_failed_read_says_why_and_a_late_answer_does_not_open_it_again(cx: &mut TestAppContext) {
    let (app, _, cx) = signed_in(Err(Failure::Other("Gateway is down".into())), cx);
    press("org", cx);
    app.read_with(cx, |app, _| match &app.shell.org_menu {
        Some(OrgMenu::Failed(why)) => assert_eq!(why, "Couldn't load your organizations: Gateway is down"),
        _ => panic!("it says nothing"),
    });
    press("org", cx);
    let (send, answer) = oneshot::channel::<Answer>();
    let answer = Rc::new(RefCell::new(Some(answer)));
    app.update(cx, |app, _| {
        app.read_orgs = Some(Rc::new(move || {
            let answer = answer.borrow_mut().take().expect("one read");
            async move { answer.await.expect("an answer") }.boxed_local()
        }));
    });
    press("org", cx);
    app.read_with(cx, |app, _| {
        assert!(matches!(app.shell.org_menu, Some(OrgMenu::Loading)))
    });
    press("org", cx);
    send.send(Ok(orgs())).expect("it still waits");
    draw(cx);
    assert!(!is_open(&app, cx));
}

#[gpui_kit::test]
fn the_preview_has_nothing_to_switch_to(cx: &mut TestAppContext) {
    let (app, _, cx) = signed_in(Ok(orgs()), cx);
    app.update(cx, |app, cx| {
        app.read_orgs = None;
        app.start_preview(cx);
    });
    draw(cx);
    assert!(cx.debug_bounds("org").is_none());
    cx.simulate_keystrokes("ctrl-alt-o");
    assert!(!is_open(&app, cx));
}
