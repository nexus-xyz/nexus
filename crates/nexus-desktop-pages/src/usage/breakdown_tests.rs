//! Breakdown keeps identity and exact spend readable when its metrics wrap.

#[path = "../budgets_test_support.rs"]
#[allow(dead_code)]
mod support;

use super::super::{By, Load, Report, Tab, UsagePage, spend_text};
use gpui_kit::{
    AppContext, Bounds, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, PlatformInput,
    TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::{Value, json};
use std::sync::Arc;
use support::backend::BackendFixture;

fn report_json() -> Value {
    json!({
        "totals": {"spentUsdDecimal": "0.002814", "calls": 11, "inputTokens": 1500, "outputTokens": 300, "errorRate": 0.0909},
        "groups": [{"key": "g1", "label": "Factory Services Frontend Interfaces", "share": 0.71, "slug": "fsfi",
            "level": "Department", "hasChildren": true, "spentUsdDecimal": "0.002814", "calls": 9,
            "inputTokens": 1000, "outputTokens": 200, "errorRate": 0.01}], "series": []})
}

fn report() -> Report {
    Report::parse(&report_json()).unwrap()
}

fn fixture_with_gateway(cx: &mut TestAppContext) -> (Entity<UsagePage>, VisualTestContext, Arc<BackendFixture>) {
    support::init(cx);
    let gateway = BackendFixture::new();
    let backend = gateway.clone();
    let mut page = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|cx| {
            let mut page = UsagePage::new(support::ctx(window, gateway.clone()), window, cx);
            page.tab = Tab::Breakdown;
            page
        });
        page = Some(entity.clone());
        support::Host(entity.into())
    });
    cx.run_until_parked();
    (
        page.unwrap(),
        VisualTestContext::from_window(window.into(), cx),
        backend,
    )
}

fn fixture(cx: &mut TestAppContext) -> (Entity<UsagePage>, VisualTestContext) {
    let (page, v, _) = fixture_with_gateway(cx);
    (page, v)
}
fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
    visual.run_until_parked();
}
fn bounds(visual: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    visual.debug_bounds(selector).expect("selector draws")
}
fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left() - px(0.5) && inner.right() <= outer.right() + px(0.5)
}
fn shape_width(visual: &mut VisualTestContext, text: &str) -> Pixels {
    visual.update(|window, _| {
        let run = window.text_style().to_run(text.len());
        let system = window.text_system();
        system.shape_line(text.to_string().into(), px(13.), &[run], None).width
    })
}
fn show(page: &Entity<UsagePage>, visual: &mut VisualTestContext, by: By, groups: Report, open: bool) {
    page.update(&mut visual.cx, |page, cx| {
        page.by = by;
        page.open_teams.clear();
        if open {
            page.open_teams.insert("fsfi".into(), Load::Ready(report()));
        }
        page.breakdown = Load::Ready(groups);
        cx.notify();
    });
}

fn focus(visual: &mut VisualTestContext, selector: &'static str) {
    let position = bounds(visual, selector).center();
    visual.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
    draw(visual);
}

fn press(visual: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    let down = KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    };
    visual.update(|window, cx| {
        window.dispatch_event(PlatformInput::KeyDown(down), cx);
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    });
    draw(visual);
}

fn tab_focused(page: &Entity<UsagePage>, v: &mut VisualTestContext) -> bool {
    let handle = page.read_with(&v.cx, |page, _| page.breakdown_focus.clone());
    v.update(|window, _| handle.is_focused(window))
}

fn take_drill_request(gateway: &BackendFixture) -> support::backend::Pending {
    let mut pending = gateway.pending.lock().unwrap();
    let index = pending
        .iter()
        .position(|request| request.path.contains("under=fsfi"))
        .expect("the drill sends a usage read");
    pending.remove(index)
}

fn aria_nodes(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            if let Some(aria) = map.get("aria") {
                found.push(aria.clone());
            }
            for inner in map.values() {
                aria_nodes(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|inner| aria_nodes(inner, found)),
        _ => {}
    }
}

fn a11y_nodes(v: &mut VisualTestContext) -> Vec<Value> {
    v.update(|window, cx| {
        window.force_a11y_active();
        window.refresh();
        window.draw(cx).clear(cx);
    });
    v.run_until_parked();
    let text = v
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .expect("a tree after a frame");
    let tree: Value = serde_json::from_str(&text).expect("the tree is JSON");
    let mut found = Vec::new();
    aria_nodes(&tree, &mut found);
    found
}

fn aria_node<'a>(nodes: &'a [Value], role: &str, label: &str) -> Option<&'a Value> {
    nodes
        .iter()
        .find(|node| node["role"].as_str() == Some(role) && node["label"].as_str() == Some(label))
}

fn metrics_inline(metrics: Bounds<Pixels>, spend: Bounds<Pixels>) -> bool {
    metrics.left() >= spend.right() - px(0.5)
}

#[gpui_kit::test]
fn rows_keep_identity_exact_spend_and_metrics_at_540_588_and_920(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    for by in [By::Team, By::Person, By::Model] {
        show(&page, &mut v, by, report(), false);
        for width in [540., 588., 920.] {
            v.simulate_resize(size(px(width), px(1600.)));
            draw(&mut v);
            let col = bounds(&mut v, "usage-column");
            let exact = shape_width(&mut v, &spend_text(0.002814));
            for name in [
                "usage-break-title",
                "usage-break-spent",
                "usage-break-share",
                "usage-break-head-spent",
                "usage-break-head-share",
                "usage-break-total-label",
                "usage-break-total-spent",
            ] {
                assert!(inside(bounds(&mut v, name), col), "at {width}px {name} leaves");
            }
            let t = bounds(&mut v, "usage-break-title");
            let s = bounds(&mut v, "usage-break-spent");
            let m = bounds(&mut v, "usage-break-share");
            let clear = m.left() >= s.right() - px(0.5) || m.top() >= t.bottom() - px(0.5);
            assert!(t.size.width >= px(140.), "narrow title {width}");
            assert!(m.size.width >= px(150.), "narrow share {width}");
            assert!(s.size.width >= px(90.), "narrow spend {width}");
            assert!(exact <= s.size.width + px(1.), "clip spend {width}");
            assert!(clear, "hit {width}");
        }
    }
}

#[gpui_kit::test]
fn nested_people_keep_identity_exact_spend_and_metrics(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    show(&page, &mut v, By::Team, report(), true);
    for width in [540., 920.] {
        v.simulate_resize(size(px(width), px(1600.)));
        draw(&mut v);
        let col = bounds(&mut v, "usage-column");
        for name in ["usage-break-title", "usage-break-spent", "usage-break-share"] {
            assert!(inside(bounds(&mut v, name), col), "at {width}px {name} leaves");
        }
        let t = bounds(&mut v, "usage-break-title");
        let s = bounds(&mut v, "usage-break-spent");
        assert!(t.left() >= col.left() + px(40.), "nested indent {width}");
        assert!(t.size.width >= px(140.), "nested title {width}");
        assert!(s.size.width >= px(90.), "nested spend {width}");
    }
}

#[gpui_kit::test]
fn keyboard_opens_the_expander_and_drills_into_the_row(cx: &mut TestAppContext) {
    let (page, mut v, gateway) = fixture_with_gateway(cx);
    show(&page, &mut v, By::Team, report(), false);
    v.simulate_resize(size(px(588.), px(1200.)));
    draw(&mut v);
    focus(&mut v, "usage-break-expander");
    press(&mut v, "space");
    assert!(page.read_with(&v.cx, |p, _| p.open_teams.contains_key("fsfi")));
    focus(&mut v, "usage-break-title");
    let scroll = page.read_with(&v.cx, |p, _| p.ctx.settings_fields.scroll());
    scroll.set_offset(point(px(0.), px(-120.)));
    press(&mut v, "enter");
    assert_eq!(page.read_with(&v.cx, |p, _| p.under.clone()), Some("fsfi".into()));
    assert!(tab_focused(&page, &mut v), "pending drill focuses the Breakdown tab");
    assert_eq!(
        page.read_with(&v.cx, |p, _| p.ctx.settings_fields.scroll().offset().y),
        px(0.),
        "the focused Breakdown tab is revealed"
    );
    support::answer(take_drill_request(&gateway), report_json(), &mut v.cx);
    draw(&mut v);
    assert!(
        tab_focused(&page, &mut v),
        "completed drill keeps the Breakdown tab focused"
    );
    assert_eq!(page.read_with(&v.cx, |p, _| p.under.clone()), Some("fsfi".into()));
}

#[gpui_kit::test]
fn keyboard_drill_keeps_focus_for_empty_and_failed_reports(cx: &mut TestAppContext) {
    let (page, mut v, gateway) = fixture_with_gateway(cx);
    v.simulate_resize(size(px(588.), px(1200.)));
    for body in [
        json!({"totals": {"calls": 0, "inputTokens": 0, "outputTokens": 0}, "groups": [], "series": []}),
        json!({"unexpected": true}),
    ] {
        page.update(&mut v.cx, |page, cx| {
            page.by = By::Team;
            page.under = None;
            page.open_teams.clear();
            page.breakdown = Load::Ready(report());
            cx.notify();
        });
        draw(&mut v);
        focus(&mut v, "usage-break-title");
        press(&mut v, "enter");
        assert!(tab_focused(&page, &mut v), "pending drill focuses the Breakdown tab");
        support::answer(take_drill_request(&gateway), body, &mut v.cx);
        draw(&mut v);
        assert!(
            tab_focused(&page, &mut v),
            "finished drill keeps the Breakdown tab focused"
        );
    }
}

#[gpui_kit::test]
fn header_cells_use_the_small_heading_size(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    page.update(&mut v.cx, |page, _| {
        page.ctx.org_name = "Factory Services Frontend Interfaces".into();
    });
    show(&page, &mut v, By::Team, report(), false);
    v.simulate_resize(size(px(920.), px(1600.)));
    draw(&mut v);
    let label = bounds(&mut v, "usage-break-head-label");
    assert!(label.size.height <= px(19.), "the grouping label is 11px: {label:?}");
    for name in [
        "usage-break-head-spent",
        "usage-break-head-share",
        "usage-break-head-days",
        "usage-break-head-calls",
        "usage-break-head-tokens",
        "usage-break-head-errors",
    ] {
        let cell = bounds(&mut v, name);
        assert!(
            (cell.size.height - label.size.height).abs() <= px(0.5),
            "{name} height {:?} differs from the grouping label {:?}",
            cell.size.height,
            label.size.height
        );
    }
}

#[gpui_kit::test]
fn header_row_and_total_wrap_at_the_same_width(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    show(&page, &mut v, By::Team, report(), false);
    for width in [790., 796., 804., 812.] {
        v.simulate_resize(size(px(width), px(1600.)));
        draw(&mut v);
        let head = metrics_inline(
            bounds(&mut v, "usage-break-head-metrics"),
            bounds(&mut v, "usage-break-head-spent"),
        );
        let row = metrics_inline(
            bounds(&mut v, "usage-break-row-metrics"),
            bounds(&mut v, "usage-break-spent"),
        );
        let total = metrics_inline(
            bounds(&mut v, "usage-break-total-metrics"),
            bounds(&mut v, "usage-break-total-spent"),
        );
        assert_eq!(head, row, "header and row wrap alike at {width}px");
        assert_eq!(head, total, "total wraps like the header at {width}px");
        assert_eq!(head, width >= 794., "wrap threshold at {width}px");
        let row_spend = bounds(&mut v, "usage-break-spent");
        for name in ["usage-break-head-spent", "usage-break-total-spent"] {
            let spend = bounds(&mut v, name);
            assert!(
                (spend.right() - row_spend.right()).abs() <= px(0.5),
                "{name} aligns with the row spend at {width}px: {spend:?} vs {row_spend:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn breakdown_stays_contained_at_296px_including_nested_people(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    v.simulate_resize(size(px(296.), px(1600.)));
    for open in [false, true] {
        show(&page, &mut v, By::Team, report(), open);
        draw(&mut v);
        let col = bounds(&mut v, "usage-column");
        for name in [
            "usage-break-title",
            "usage-break-spent",
            "usage-break-row-metrics",
            "usage-break-share",
            "usage-break-head-label",
            "usage-break-head-spent",
            "usage-break-head-metrics",
            "usage-break-head-share",
            "usage-break-head-days",
            "usage-break-head-calls",
            "usage-break-head-tokens",
            "usage-break-head-errors",
            "usage-break-total-label",
            "usage-break-total-spent",
            "usage-break-total-metrics",
        ] {
            let inner = bounds(&mut v, name);
            assert!(
                inside(inner, col),
                "at 296px open={open} {name} leaves: {inner:?} vs {col:?}"
            );
        }
        let title = bounds(&mut v, "usage-break-title");
        let spend = bounds(&mut v, "usage-break-spent");
        let metrics = bounds(&mut v, "usage-break-row-metrics");
        if open {
            assert!(
                title.left() >= col.left() + px(40.),
                "nested indent at 296px: {title:?}"
            );
        }
        assert!(
            metrics.left() >= spend.right() - px(0.5) || metrics.top() >= title.bottom() - px(0.5),
            "metrics clear at 296px open={open}"
        );
    }
}

#[gpui_kit::test]
fn expander_and_drill_title_are_named_with_expanded_state(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    show(&page, &mut v, By::Team, report(), false);
    v.simulate_resize(size(px(588.), px(1200.)));
    draw(&mut v);
    let name = "Factory Services Frontend Interfaces";
    let people = format!("People in {name}");
    let open = format!("Open {name}");
    let nodes = a11y_nodes(&mut v);
    let expander = aria_node(&nodes, "Button", &people).expect("named expander button");
    assert_eq!(expander["expanded"].as_bool(), Some(false), "collapsed by default");
    assert!(aria_node(&nodes, "Link", &open).is_some(), "named drill link");
    focus(&mut v, "usage-break-expander");
    press(&mut v, "space");
    let nodes = a11y_nodes(&mut v);
    let expander = aria_node(&nodes, "Button", &people).expect("named expander button after toggle");
    assert_eq!(expander["expanded"].as_bool(), Some(true), "expanded after toggle");
    page.update(&mut v.cx, |page, cx| {
        page.everyone = true;
        page.open_teams.clear();
        cx.notify();
    });
    draw(&mut v);
    let nodes = a11y_nodes(&mut v);
    assert!(
        aria_node(&nodes, "Button", &people).is_none(),
        "an inactive expander is not an actionable button"
    );
}

#[gpui_kit::test]
fn an_unrelated_report_refresh_keeps_focus_off_the_breakdown_tab(cx: &mut TestAppContext) {
    let (page, mut v) = fixture(cx);
    show(&page, &mut v, By::Team, report(), false);
    v.simulate_resize(size(px(588.), px(1200.)));
    draw(&mut v);
    focus(&mut v, "usage-break-expander");
    assert!(v.update(|window, cx| window.focused(cx)).is_some());
    page.update(&mut v.cx, |page, cx| {
        page.breakdown = Load::Ready(report());
        cx.notify();
    });
    draw(&mut v);
    assert!(!tab_focused(&page, &mut v), "a refresh does not move focus to the tab");
    assert!(
        v.update(|window, cx| window.focused(cx)).is_some(),
        "the row control keeps focus"
    );
}
