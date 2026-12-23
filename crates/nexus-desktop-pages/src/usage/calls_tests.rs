//! Calls keep the caller, cost and detail in the visible column.
#[path = "../budgets_test_support.rs"]
#[allow(dead_code)]
mod support;
use super::super::{CallPage, Load, Me, Tab, UsagePage};
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use std::sync::Arc;
use support::backend::BackendFixture;

fn call(ix: usize) -> Value {
    json!({"id": format!("c{ix}"), "at": "2026-12-09T14:05:00Z", "status": "settled",
        "userId": "user", "costUsd": "0.001234", "model": "maker/model", "inputTokens": 1200})
}

fn fixture(cx: &mut TestAppContext) -> (Entity<UsagePage>, Arc<BackendFixture>, &mut VisualTestContext) {
    support::init(cx);
    let gateway = BackendFixture::new();
    let (page, cx) = cx.add_window_view(|window, cx| {
        window.activate_window();
        let mut page = UsagePage::new(support::ctx(window, gateway.clone()), window, cx);
        page.tab = Tab::Calls;
        page.me = Load::Ready(Me {
            permissions: vec!["spend.read_all".into()],
            ..Default::default()
        });
        let mut calls: Vec<_> = (0..50).map(call).collect();
        calls[0] = json!({"id":"c0", "at":"2026-12-10T14:05:00Z", "userId":"user",
            "status":"refused", "overspendLevel":"person", "costUsd":"12345.678901"});
        page.calls = Load::Ready(CallPage::parse(&json!({"calls":calls})).unwrap());
        page
    });
    (page, gateway, cx)
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} draws"))
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left() - px(0.5) && inner.right() <= outer.right() + px(0.5)
}

#[gpui_kit::test]
fn compact_calls_keep_the_date_refusal_reason_caller_and_exact_cost(cx: &mut TestAppContext) {
    let (_, _, cx) = fixture(cx);
    for width in [540., 296., 400., 860., 920., 540.] {
        cx.simulate_resize(size(px(width), px(680.)));
        draw(cx);
        let column = bounds(cx, "usage-column");
        let person = bounds(cx, "usage-call-person-0");
        let cost = bounds(cx, "usage-call-cost-0");
        assert!(person.size.width >= px(80.), "{width}: {person:?}");
        assert!(person.right() < cost.left());
        assert!(inside(cost, column) && cost.size.width >= px(100.), "{width}: {cost:?}");
        if width < 900. {
            assert!(bounds(cx, "usage-call-time-0").size.width >= px(80.));
            assert!(bounds(cx, "usage-call-status-0").size.height > px(20.));
        }
        for id in ["usage-call-source-0", "usage-call-model-0", "usage-call-tokens-0"] {
            assert_eq!(cx.debug_bounds(id).is_some(), width == 920., "{width}: {id}");
        }
    }
}

#[gpui_kit::test]
fn wide_rows_fit_920_and_keep_every_column_aligned(cx: &mut TestAppContext) {
    let (_, _, cx) = fixture(cx);
    cx.simulate_resize(size(px(920.), px(680.)));
    draw(cx);
    let column = bounds(cx, "usage-column");
    for (head, body) in [
        ("usage-calls-head-time", "usage-call-time-0"),
        ("usage-calls-head-person", "usage-call-person-0"),
        ("usage-calls-head-source", "usage-call-source-0"),
        ("usage-calls-head-model", "usage-call-model-0"),
        ("usage-calls-head-status", "usage-call-status-0"),
        ("usage-calls-head-tokens", "usage-call-tokens-0"),
        ("usage-calls-head-cost", "usage-call-cost-0"),
    ] {
        let (h, b) = (bounds(cx, head), bounds(cx, body));
        assert_eq!((h.left(), h.right()), (b.left(), b.right()), "{head}");
        assert!(inside(b, column), "{body} leaves the column");
    }
}

#[gpui_kit::test]
fn last_of_fifty_calls_opens_from_search_or_its_row_without_losing_filters(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let (page, _, cx) = fixture(cx);
    page.update(cx, |p, _| p.filters.day = Some("2026-12-09".into()));
    let scroll = page.read_with(cx, |p, _| p.ctx.settings_fields.scroll());
    let search = page.read_with(cx, |p, _| p.call_id.clone());
    for (width, by_id) in [(540., true), (920., true), (540., false), (920., false)] {
        cx.simulate_resize(size(px(width), px(680.)));
        draw(cx);
        if by_id {
            search.update_in(cx, |input, window, cx| {
                input.set_value("c49", window, cx);
                input.focus_handle(cx).focus(window, cx);
            });
            for _ in 0..2 {
                scroll.set_offset(Default::default());
                draw(cx);
                cx.simulate_keystrokes("enter");
                draw(cx);
                assert!(bounds(cx, "usage-call-close").bottom() < px(540.), "reveal each search");
            }
        } else {
            scroll.scroll_to_bottom();
            draw(cx);
            let row = bounds(cx, "usage-call-49").center();
            assert!(row.y > px(0.) && row.y < px(680.));
            cx.simulate_click(row, Modifiers::none());
        }
        draw(cx);
        let detail = bounds(cx, "usage-call-detail");
        let bottom = bounds(cx, "usage-call-49").bottom();
        assert!(inside(detail, bounds(cx, "usage-column")));
        assert!(detail.top() >= bottom && detail.top() <= bottom + px(24.));
        page.update(cx, |p, cx| {
            assert_eq!(p.selected.as_deref(), Some("c49"));
            p.all_fields = true;
            cx.notify();
        });
        draw(cx);
        assert!(bounds(cx, "usage-call-detail").size.height > detail.size.height);
        let close = bounds(cx, "usage-call-close").center();
        assert!(close.y > px(0.) && close.y < px(530.), "detail at {close:?}");
        cx.simulate_click(close, Modifiers::none());
        draw(cx);
        if by_id {
            assert!(cx.update(|window, cx| search.read(cx).focus_handle(cx).is_focused(window)));
        }
        page.read_with(cx, |p, _| {
            assert!(p.selected.is_none() && p.detail.is_none());
            assert_eq!(p.filters.day.as_deref(), Some("2026-12-09"));
        });
    }
}

#[gpui_kit::test]
fn keyboard_close_returns_to_the_call(cx: &mut TestAppContext) {
    let (page, _, cx) = fixture(cx);
    cx.simulate_resize(size(px(540.), px(680.)));
    draw(cx);
    let first = bounds(cx, "usage-call-0").center();
    cx.simulate_click(first, Modifiers::none());
    draw(cx);
    let row = cx.update(|window, cx| window.focused(cx).expect("row focus"));
    cx.update(|window, cx| {
        window.focus_next(cx);
        window.focus_next(cx);
    });
    draw(cx);
    for expected in [None, Some("c0")] {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        draw(cx);
        assert_eq!(page.read_with(cx, |p, _| p.selected.clone()).as_deref(), expected);
        assert!(cx.update(|window, _| row.is_focused(window)), "return focus to row");
    }
}

#[gpui_kit::test]
fn unlisted_call_opens_above_the_list_only_with_read_access(cx: &mut TestAppContext) {
    let (page, gateway, cx) = fixture(cx);
    cx.simulate_resize(size(px(540.), px(680.)));
    page.update(cx, |p, cx| p.open_call("c99".into(), cx));
    draw(cx);
    let pending = gateway.take(&nexus_client::spend::call("c99"));
    support::answer(pending, call(99), cx);
    draw(cx);
    page.read_with(cx, |p, _| {
        assert!(matches!(&p.detail, Some(Load::Ready(call)) if call.id == "c99"));
    });
    let detail = bounds(cx, "usage-call-detail");
    assert!(inside(detail, bounds(cx, "usage-column")));
    assert!(detail.bottom() <= bounds(cx, "usage-call-list").top());
    for me in [Load::Loading, Load::Failed("denied".into()), Load::Ready(Me::default())] {
        page.update(cx, |p, cx| {
            p.me = me;
            cx.notify();
        });
        draw(cx);
        assert!(cx.debug_bounds("usage-call-list").is_none());
        assert!(cx.debug_bounds("usage-call-detail").is_none());
    }
}
