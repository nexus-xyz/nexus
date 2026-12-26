//! Overview routes/setup geometry and the login command copy control.

#[path = "budgets_test_support.rs"]
mod support;

use super::*;
use core::prelude::v1::test;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Pixels,
    TestAppContext, VisualTestContext, px, size,
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use support::{Host, answer, backend::BackendFixture};

type Log = Rc<RefCell<Vec<&'static str>>>;
type Fixture = (Entity<OverviewPage>, Arc<BackendFixture>, Log, AnyWindowHandle);

fn calls_reply() -> Value {
    json!({"calls": [{"id": "c1", "at": "2026-11-05T10:00:00Z", "status": "settled", "product": "agents",
        "userId": "u1", "agentSessionId": null, "model": "openai/gpt-6", "costUsd": "0.100000", "overspendLevel": null}]})
}

fn me(permissions: &[&str]) -> Load<Me> {
    Load::Ready(Me {
        permissions: permissions.iter().map(|p| (*p).to_string()).collect(),
        personal: false,
    })
}

fn fixture(cx: &mut TestAppContext) -> Fixture {
    support::init(cx);
    let gateway = BackendFixture::new();
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut page = None;
    let window = cx.add_window(|window, cx| {
        let mut ctx = support::ctx(window, gateway.clone());
        let nav_log = log.clone();
        ctx.device.navigate = Rc::new(move |page, _, _| {
            nav_log
                .borrow_mut()
                .push(if page == PageId::Usage { "usage" } else { "other" })
        });
        let code_log = log.clone();
        ctx.device.new_code_session = Rc::new(move |_, _| code_log.borrow_mut().push("code"));
        let view = cx.new(move |cx| {
            let mut page = OverviewPage::new(ctx, cx);
            page.me = me(&["spend.read_all"]);
            page.setup = Setup {
                keys: Some(false),
                cli: Some(false),
                github: Some(false),
                team: Some(false),
            };
            page.calls_at = chrono_lite::parse("2026-11-05T10:05:00Z").unwrap();
            page.calls = Some(Load::Ready(calls_of(&calls_reply()).unwrap()));
            page
        });
        page = Some(view.clone());
        Host(view.into())
    });
    cx.run_until_parked();
    answer(gateway.take(nexus_client::account::TOKENS), json!({"tokens": []}), cx);
    (page.unwrap(), gateway, log, window.into())
}

fn show(visual: &mut VisualTestContext, width: f32) {
    visual.simulate_resize(size(px(width), px(1200.)));
    draw(visual);
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} draws"))
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left() - px(0.5)
        && inner.right() <= outer.right() + px(0.5)
        && inner.top() >= outer.top() - px(0.5)
        && inner.bottom() <= outer.bottom() + px(0.5)
}

fn shaped_width(cx: &mut VisualTestContext, text: &str, size: f32) -> f32 {
    cx.update(|window, _| {
        let run = gpui_kit::TextRun {
            len: text.len(),
            font: gpui_kit::Font {
                family: "Geist Mono".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let line = window
            .text_system()
            .shape_line(text.to_string().into(), px(size), &[run], None);
        f32::from(line.width)
    })
}

fn focus_next(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    draw(cx);
}

fn press(cx: &mut VisualTestContext, key: &str) {
    let os = cx.read(|cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).unwrap();
    cx.update(|window, cx| {
        let down = KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    });
}

fn requests(gateway: &BackendFixture) -> Vec<(crate::gateway::Verb, String, Option<Value>)> {
    let pending = gateway.pending.lock().unwrap();
    pending
        .iter()
        .map(|r| (r.verb, r.path.clone(), r.body.clone()))
        .collect()
}

fn a11y(cx: &mut VisualTestContext) -> Value {
    cx.update(|window, _| window.force_a11y_active());
    draw(cx);
    let text = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    serde_json::from_str(&text).expect("tree JSON")
}

fn button<'a>(tree: &'a Value, label: &str) -> Option<&'a Value> {
    tree["nodes"]
        .as_object()?
        .values()
        .find(|node| node["aria"]["role"].as_str() == Some("Button") && node["aria"]["label"].as_str() == Some(label))
}

fn focused_label(tree: &Value) -> Option<&str> {
    let id = tree["gpui_focus"].as_str()?;
    tree["nodes"].get(id)?["aria"]["label"].as_str()
}

#[gpui_kit::test]
fn routes_and_setup_geometry_at_492_and_984_px(cx: &mut TestAppContext) {
    for (root, content, stacked) in [(588., 492., true), (860., 764., true), (1440., 984., false)] {
        let (_, _, _, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let body = bounds(&mut visual, "overview-body");
        let width = f32::from(body.size.width);
        assert!((width - content).abs() <= 1., "body {width:?} at {root}");
        let routes = bounds(&mut visual, "overview-routes");
        let setup = bounds(&mut visual, "overview-setup");
        assert!(inside(routes, body) && inside(setup, body));
        if stacked {
            assert!(setup.top() >= routes.bottom() - px(0.5), "setup stacks at {content} px");
            let width = f32::from(routes.size.width);
            assert!((width - content).abs() <= 1., "routes {width} at {content}");
        } else {
            let beside = setup.left() >= routes.right() - px(0.5);
            assert!(beside, "setup beside routes at {content}");
            assert!((f32::from(setup.size.width) - 320.).abs() <= 1.);
            assert!(routes.size.width >= px(600.));
        }
    }
}

#[gpui_kit::test]
fn setup_stays_contained_at_296_px_body(cx: &mut TestAppContext) {
    let (_, _, _, window) = fixture(cx);
    let mut visual = VisualTestContext::from_window(window, cx);
    show(&mut visual, 392.);
    let body = bounds(&mut visual, "overview-body");
    let width = f32::from(body.size.width);
    assert!((width - 296.).abs() <= 1., "body {width:?}");
    let setup = bounds(&mut visual, "overview-setup");
    let command = bounds(&mut visual, "overview-setup-command");
    let copy = bounds(&mut visual, "overview-setup-copy");
    assert!(inside(setup, body), "setup outside body");
    assert!(inside(command, setup) && inside(copy, setup), "outside setup");
    assert!(inside(command, body) && inside(copy, body), "command/copy outside body");
    assert!(copy.left() >= command.right() - px(0.5), "copy not beside command");
    assert!(copy.size.width >= px(24.) && copy.size.height >= px(24.));
}

#[gpui_kit::test]
fn login_command_fits_the_setup_card_at_860_and_1440(cx: &mut TestAppContext) {
    for root in [588., 860., 1440.] {
        let (_, _, _, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let setup = bounds(&mut visual, "overview-setup");
        let command = bounds(&mut visual, "overview-setup-command");
        let copy = bounds(&mut visual, "overview-setup-copy");
        assert!(inside(command, setup) && inside(copy, setup), "outside at {root}");
        assert!(copy.left() >= command.right() - px(0.5), "copy sits beside the command");
        let needed = shaped_width(&mut visual, "nexus auth login", 11.);
        let width = f32::from(command.size.width);
        assert!(width >= needed + 12. - 0.5, "clip at {root}: {needed} in {width}");
        assert!(copy.size.width >= px(24.) && copy.size.height >= px(24.));
    }
}

#[gpui_kit::test]
fn keyboard_copies_login_command_with_tab_and_enter_at_860_and_1440(cx: &mut TestAppContext) {
    for root in [860., 1440.] {
        let (_, gateway, log, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let before = requests(&gateway);
        visual.write_to_clipboard(gpui_kit::ClipboardItem::new_string("seed".into()));
        let tree = a11y(&mut visual);
        assert!(button(&tree, "Copy login command").is_some(), "named Copy at {root}");
        assert!(button(&tree, "Copied").is_none(), "feedback before copy at {root}");
        focus_next(&mut visual);
        press(&mut visual, "enter");
        draw(&mut visual);
        assert_eq!(&log.borrow()[..], ["code"], "first stop at {root}");
        let copied = visual.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("seed"));
        focus_next(&mut visual);
        press(&mut visual, "enter");
        draw(&mut visual);
        assert_eq!(&log.borrow()[..], ["code", "usage"], "second stop at {root}");
        let copied = visual.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("seed"));
        focus_next(&mut visual);
        let tree = a11y(&mut visual);
        assert_eq!(focused_label(&tree), Some("Copy login command"), "Copy focus at {root}");
        press(&mut visual, "enter");
        draw(&mut visual);
        assert_eq!(&log.borrow()[..], ["code", "usage"], "Copy navigates at {root}");
        let copied = visual.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("nexus auth login"));
        assert_eq!(requests(&gateway), before, "copying sends no request");
        let tree = a11y(&mut visual);
        assert!(button(&tree, "Copied").is_some(), "copied feedback at {root}");
        assert_eq!(focused_label(&tree), Some("Copied"), "focus kept at {root}");
        assert!(visual.debug_bounds("overview-setup-copy").is_some());
    }
}

#[gpui_kit::test]
fn blocked_steps_stay_locked_or_open_by_permission_at_860_and_1440(cx: &mut TestAppContext) {
    for root in [860., 1440.] {
        let (page, gateway, _, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let before = requests(&gateway);
        let setup = bounds(&mut visual, "overview-setup");
        let locked = [
            "overview-setup-locked-keys",
            "overview-setup-locked-team",
            "overview-setup-locked-github",
        ];
        let open = [
            "overview-setup-go-keys",
            "overview-setup-go-team",
            "overview-setup-go-github",
        ];
        for selector in &locked {
            assert!(inside(bounds(&mut visual, selector), setup), "{selector} escapes setup");
        }
        for selector in &open {
            assert!(visual.debug_bounds(selector).is_none(), "{selector} must stay locked");
        }
        page.update(cx, |page, cx| {
            page.me = me(&[
                "spend.read_all",
                "provider_keys.manage",
                "members.invite",
                "repositories.manage",
            ]);
            cx.notify();
        });
        draw(&mut visual);
        for selector in &open {
            assert!(inside(bounds(&mut visual, selector), setup), "{selector} escapes setup");
        }
        for selector in &locked {
            assert!(visual.debug_bounds(selector).is_none(), "{selector} no longer locks");
        }
        assert_eq!(requests(&gateway), before, "permissions do not write");
    }
}

#[gpui_kit::test]
fn dismissal_hides_finish_setup_without_writing(cx: &mut TestAppContext) {
    let (page, gateway, _, window) = fixture(cx);
    let mut visual = VisualTestContext::from_window(window, cx);
    show(&mut visual, 860.);
    let before = requests(&gateway);
    let setup = bounds(&mut visual, "overview-setup");
    let dismiss = bounds(&mut visual, "overview-setup-dismiss");
    assert!(inside(dismiss, setup), "dismiss sits inside setup");
    visual.simulate_click(dismiss.center(), Modifiers::none());
    draw(&mut visual);
    assert!(visual.debug_bounds("overview-setup").is_none(), "dismissal hides setup");
    assert!(visual.debug_bounds("overview-routes").is_some(), "routes stay");
    assert_eq!(requests(&gateway), before, "dismissal sends no request");
    assert!(page.read_with(&visual.cx, |page, _| page.dismissed && page.setup.known()));
}

#[gpui_kit::test]
fn figure_cards_in_one_row_share_a_height(cx: &mut TestAppContext) {
    let (page, _, _, window) = fixture(cx);
    page.update(cx, |page, cx| {
        let budget = json!({"budgetUsd": 100, "periodSpentUsd": 0.002814, "remainingUsd": 99.997186});
        page.spend = Load::Ready(Spend::parse(&budget).unwrap());
        cx.notify();
    });
    let mut visual = VisualTestContext::from_window(window, cx);
    for root in [588., 1008., 1408.] {
        show(&mut visual, root);
        let budget = bounds(&mut visual, "overview-budget");
        let calls = bounds(&mut visual, "overview-calls");
        assert!(
            (budget.top() - calls.top()).abs() <= px(0.5),
            "{root}: {budget:?} {calls:?}"
        );
        assert!(
            (budget.bottom() - calls.bottom()).abs() <= px(0.5),
            "{root}: {budget:?} {calls:?}"
        );
    }
}
