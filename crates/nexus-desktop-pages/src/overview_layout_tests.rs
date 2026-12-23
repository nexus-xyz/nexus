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

fn calls_reply() -> Value {
    json!({"calls": [{"id": "c1", "at": "2026-11-05T10:00:00Z", "status": "settled", "product": "agents",
        "userId": "u1", "agentSessionId": null, "model": "openai/gpt-6", "costUsd": "0.100000", "overspendLevel": null}]})
}

fn fixture(
    cx: &mut TestAppContext,
) -> (
    Entity<OverviewPage>,
    Arc<BackendFixture>,
    Rc<RefCell<Vec<&'static str>>>,
    AnyWindowHandle,
) {
    support::init(cx);
    let gateway = BackendFixture::new();
    let log: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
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
        let fix_log = log.clone();
        ctx.fixer = crate::setup::Fixer::new(Some("example".into()), move |_, _, _, _| {
            fix_log.borrow_mut().push("fix")
        });
        let view = cx.new(move |cx| {
            let mut page = OverviewPage::new(ctx, cx);
            page.me = Load::Ready(Me {
                permissions: vec!["spend.read_all".into()],
                personal: false,
            });
            page.setup = Setup {
                keys: Some(false),
                cli: Some(false),
                github: Some(false),
                team: Some(false),
            };
            page.calls_at = chrono_lite::parse("2026-11-05T10:05:00Z").unwrap();
            page.calls = Some(Load::Ready(calls_of(&calls_reply()).unwrap()));
            page.sessions = Load::Ready(Vec::new());
            page.products = Load::Ready(Products {
                products: Vec::new(),
                down: 0,
            });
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

fn press_key(cx: &mut VisualTestContext, key: &str) {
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
    gateway
        .pending
        .lock()
        .unwrap()
        .iter()
        .map(|r| (r.verb, r.path.clone(), r.body.clone()))
        .collect()
}

#[gpui_kit::test]
fn routes_and_setup_geometry_at_492_and_984_px(cx: &mut TestAppContext) {
    for (root, content, stacked) in [(588., 492., true), (860., 764., true), (1440., 984., false)] {
        let (_, _, _, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let body = bounds(&mut visual, "overview-body");
        assert!(
            (f32::from(body.size.width) - content).abs() <= 1.,
            "{content} px body at {root} px: {:?}",
            body.size.width
        );
        let routes = bounds(&mut visual, "overview-routes");
        let setup = bounds(&mut visual, "overview-setup");
        assert!(inside(routes, body) && inside(setup, body));
        if stacked {
            assert!(setup.top() >= routes.bottom() - px(0.5), "setup stacks at {content} px");
            assert!(
                (f32::from(routes.size.width) - content).abs() <= 1.,
                "routes fill {content} px"
            );
        } else {
            assert!(
                setup.left() >= routes.right() - px(0.5),
                "setup sits beside routes at {content} px"
            );
            assert!((f32::from(setup.size.width) - 320.).abs() <= 1.);
            assert!(routes.size.width >= px(600.));
        }
    }
}

#[gpui_kit::test]
fn login_command_fits_the_setup_card_at_860_and_1440(cx: &mut TestAppContext) {
    for root in [860., 1440.] {
        let (_, _, _, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let setup = bounds(&mut visual, "overview-setup");
        let command = bounds(&mut visual, "overview-setup-command");
        let copy = bounds(&mut visual, "overview-setup-copy");
        assert!(
            inside(command, setup) && inside(copy, setup),
            "at {root}: {command:?} and {copy:?} in {setup:?}"
        );
        assert!(copy.left() >= command.right() - px(0.5), "copy sits beside the command");
        let needed = shaped_width(&mut visual, "nexus auth login", 11.);
        assert!(
            f32::from(command.size.width) >= needed + 8.,
            "the command clips at {root} px: {needed} needed in {:?}",
            command.size.width
        );
        assert!(copy.size.width >= px(24.) && copy.size.height >= px(24.));
        let inner = f32::from(setup.size.width) - 28.;
        let heading = shaped_width(&mut visual, SETUP_HEADING, 14.);
        let progress = shaped_width(&mut visual, "0/5", 12.);
        assert!(
            heading + 8. + progress + 8. + 22. <= inner + 1.,
            "the setup heading fits at {root}: {heading}px in {inner}px"
        );
        let cli = shaped_width(&mut visual, CLI_SIGN_IN_LABEL, 13.);
        assert!(
            cli <= inner - 22. + 1.,
            "the CLI step label fits at {root}: {cli}px in {inner}px"
        );
    }
}

#[gpui_kit::test]
fn keyboard_copies_login_command_with_tab_and_enter_at_860_and_1440(cx: &mut TestAppContext) {
    for root in [860., 1440.] {
        let (_, gateway, log, window) = fixture(cx);
        let mut visual = VisualTestContext::from_window(window, cx);
        show(&mut visual, root);
        let before = requests(&gateway);
        for _ in 0..3 {
            focus_next(&mut visual);
            press_key(&mut visual, "enter");
            draw(&mut visual);
        }
        assert_eq!(&log.borrow()[..], ["code", "usage"]);
        assert_eq!(
            visual.read_from_clipboard().and_then(|item| item.text()).as_deref(),
            Some("nexus auth login")
        );
        assert_eq!(requests(&gateway), before, "copying sends no request");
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
            page.me = Load::Ready(Me {
                permissions: [
                    "spend.read_all",
                    "provider_keys.manage",
                    "members.invite",
                    "repositories.manage",
                ]
                .map(String::from)
                .to_vec(),
                personal: false,
            });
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

#[test]
fn setup_labels_distinguish_gateway_and_cli_setup() {
    assert_eq!(SETUP_HEADING, "Gateway setup");
    assert_eq!(CLI_SIGN_IN_LABEL, "Sign in from the CLI");
}

#[gpui_kit::test]
fn cli_access_is_separate_from_the_other_setup_tasks(cx: &mut TestAppContext) {
    let (page, gateway, _, window) = fixture(cx);
    let mut visual = VisualTestContext::from_window(window, cx);
    show(&mut visual, 860.);
    let before = requests(&gateway);
    let setup = bounds(&mut visual, "overview-setup");
    let locked = [
        "overview-setup-locked-keys",
        "overview-setup-locked-team",
        "overview-setup-locked-github",
    ];
    for selector in ["overview-setup-command", "overview-setup-copy"]
        .into_iter()
        .chain(locked)
    {
        assert!(
            inside(bounds(&mut visual, selector), setup),
            "{selector} is inside setup without CLI access"
        );
    }
    page.update(cx, |page, cx| {
        page.setup.cli = Some(true);
        cx.notify();
    });
    draw(&mut visual);
    let setup = bounds(&mut visual, "overview-setup");
    assert!(
        visual.debug_bounds("overview-setup-command").is_none(),
        "CLI access clears the prompt"
    );
    for selector in locked {
        assert!(
            inside(bounds(&mut visual, selector), setup),
            "{selector} remains pending with CLI access"
        );
    }
    assert_eq!(requests(&gateway), before, "the setup card writes nothing");
}
