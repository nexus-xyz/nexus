//! Overview's budget panel and the page's head keep their text apart at any width: side by side when wide, stacked
//! when narrow.

#[path = "../budgets_test_support.rs"]
#[allow(dead_code)] // The shared fixture has fields this page does not read.
mod support;

use super::{Budgets, Load, Report, Spend, Tab, UsagePage, next_month};
use gpui_kit::{
    AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, px,
};
use serde_json::{Value, json};
use std::sync::Arc;

struct Sized(Entity<UsagePage>, f32);
impl Render for Sized {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(self.1)).h(px(1200.)).child(self.0.clone())
    }
}

/// The Overview of an organization with a $10 budget, drawn `width` px wide.
fn overview(width: f32, cx: &mut TestAppContext) -> &mut VisualTestContext {
    with_spend(width, 2.08, cx)
}

fn with_spend(width: f32, spent: f64, cx: &mut TestAppContext) -> &mut VisualTestContext {
    with_spend_root(width, spent, cx).1
}

fn with_spend_root(width: f32, spent: f64, cx: &mut TestAppContext) -> (Entity<Sized>, &mut VisualTestContext) {
    support::init(cx);
    let gateway = support::backend::BackendFixture::new();
    let report = Report::parse(&json!({
        "from": "2026-12-01", "to": "2026-12-09", "groupBy": "team", "scope": "org",
        "totals": { "spentUsd": spent, "calls": 218, "inputTokens": 0, "outputTokens": 0,
            "callsByStatus": { "settled": 214, "failed": 0, "refused": 4, "released": 0 }, "errorRate": 0,
            "overspendPrevented": { "calls": 4, "amountUsd": 6.17 } },
        "groups": [{"key": "team", "label": "Engineering", "spentUsd": spent}],
        "series": [{"day": "2026-12-01", "spentUsd": spent, "groups": {"team": spent}}]
    }))
    .unwrap();
    let budgets = sample_budgets();
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let page = cx.new(|cx| {
            let mut ctx = support::ctx(window, gateway);
            ctx.org_name = "Nexus Labs".into();
            let mut page = UsagePage::new(ctx, window, cx);
            page.tab = Tab::Overview;
            // No reset date: the pace runs over the current month, so its line always draws.
            page.spend = Load::Ready(Spend {
                budget: Some(10.),
                spent,
                reserved: 0.,
                remaining: 10. - spent,
                period: Some("month".into()),
                resets_at: None,
            });
            page.budgets = Load::Ready(budgets);
            page.now = Load::Ready(report.clone());
            page.before = Load::Ready(report);
            page
        });
        Sized(page, width)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (root, cx)
}

fn sample_budgets() -> Budgets {
    Budgets::parse(&json!({
        "period": "2026-12", "periodStart": "2026-12-01T00:00:00Z", "resetsAt": "2027-01-01T00:00:00Z",
        "scope": "org", "canManage": true, "canGrant": true,
        "people": [
            { "userId": "u1", "role": "owner", "limitUsd": 5, "source": "default", "spentUsd": 1,
              "reservedUsd": 0, "remainingUsd": 4, "atLimit": false, "overspendsPrevented": 0 },
            { "userId": "u2", "role": "member", "limitUsd": 5, "source": "default", "spentUsd": 0,
              "reservedUsd": 0, "remainingUsd": 5, "atLimit": false, "overspendsPrevented": 0 }
        ]
    }))
    .unwrap()
}

const LONG_TEAM: &str = "Factory Services Frontend Interfaces";
const MOVER_SELECTORS: [(&str, &str, &str, &str); 3] = [
    (
        "usage-mover-0",
        "usage-mover-label-0",
        "usage-mover-delta-0",
        "usage-mover-ratio-0",
    ),
    (
        "usage-mover-1",
        "usage-mover-label-1",
        "usage-mover-delta-1",
        "usage-mover-ratio-1",
    ),
    (
        "usage-mover-2",
        "usage-mover-label-2",
        "usage-mover-delta-2",
        "usage-mover-ratio-2",
    ),
];

fn report_with(spent: f64, groups: Value) -> Report {
    Report::parse(&json!({
        "from": "2026-12-01", "to": "2026-12-09", "groupBy": "team", "scope": "org",
        "totals": { "spentUsd": spent, "calls": 218, "inputTokens": 0, "outputTokens": 0,
            "callsByStatus": { "settled": 214, "failed": 0, "refused": 4, "released": 0 }, "errorRate": 0 },
        "groups": groups,
        "series": [{"day": "2026-12-01", "spentUsd": spent, "groups": {}}]
    }))
    .unwrap()
}

fn with_teams_root(
    width: f32,
    cx: &mut TestAppContext,
) -> (
    Entity<Sized>,
    &mut VisualTestContext,
    Arc<support::backend::BackendFixture>,
) {
    support::init(cx);
    let gateway = support::backend::BackendFixture::new();
    let team_now = report_with(
        30.,
        json!([
            {"key": "eng", "label": LONG_TEAM, "share": 0.8, "slug": "eng", "hasChildren": true,
             "spentUsd": 24, "calls": 180},
            {"key": "design", "label": "Design", "share": 0.2, "slug": "design", "hasChildren": false,
             "spentUsd": 6, "calls": 38}
        ]),
    );
    let team_before = report_with(
        16.,
        json!([
            {"key": "eng", "label": LONG_TEAM, "share": 0.75, "slug": "eng", "hasChildren": true,
             "spentUsd": 12, "calls": 140},
            {"key": "design", "label": "Design", "share": 0.25, "slug": "design", "hasChildren": false,
             "spentUsd": 4, "calls": 42}
        ]),
    );
    let model_now = report_with(
        16.,
        json!([
            {"key": "gpt", "label": "openai/gpt-5.5", "share": 1.0, "spentUsd": 15, "calls": 120}
        ]),
    );
    let model_before = report_with(
        5.,
        json!([
            {"key": "gpt", "label": "openai/gpt-5.5", "share": 1.0, "spentUsd": 5, "calls": 80}
        ]),
    );
    let caps = vec![crate::usage_caps::Read {
        slug: "eng".into(),
        name: LONG_TEAM.into(),
        answer: Some(json!({"budget": {
            "period": "month", "resetsAt": next_month(), "limitUsd": 1234567, "spentUsd": 1234567,
            "reservedUsd": 0
        }})),
    }];
    let for_page = gateway.clone();
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let page = cx.new(|cx| {
            let mut ctx = support::ctx(window, for_page.clone());
            ctx.org_name = "Nexus Labs".into();
            let mut page = UsagePage::new(ctx, window, cx);
            page.tab = Tab::Overview;
            page.spend = Load::Ready(Spend {
                budget: Some(100.),
                spent: 30.,
                reserved: 0.,
                remaining: 70.,
                period: Some("month".into()),
                resets_at: None,
            });
            page.budgets = Load::Ready(sample_budgets());
            page.me = Load::Ready(super::Me {
                permissions: Vec::new(),
                personal: false,
            });
            page.now = Load::Ready(team_now);
            page.before = Load::Ready(team_before);
            page.now_other = Load::Ready(model_now);
            page.before_other = Load::Ready(model_before);
            page.caps = Load::Ready(caps);
            page
        });
        Sized(page, width)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (root, cx, gateway)
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} draws"))
}

fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left() - px(0.5) && inner.right() <= outer.right() + px(0.5)
}

fn close(a: Pixels, b: Pixels) -> bool {
    a >= b - px(0.5) && a <= b + px(0.5)
}

fn shaped_width(cx: &mut VisualTestContext, text: &'static str, size: f32) -> Pixels {
    cx.update(|window, _| {
        let run = window.text_style().to_run(text.len());
        window
            .text_system()
            .shape_line(text.into(), px(size), &[run], None)
            .width
    })
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

/// The budget column's text stays inside it and apart, and the three captions keep a gap between them.
fn assert_budget_text_apart(cx: &mut VisualTestContext) {
    let budget = bounds(cx, "usage-budget");
    let figures = bounds(cx, "usage-figures");
    assert!(!budget.intersects(&figures), "the budget and the figures overlap");
    for selector in ["usage-budget-amount", "usage-budget-of", "usage-budget-pace"] {
        assert!(
            inside(bounds(cx, selector), budget),
            "{selector} runs out of the budget column"
        );
    }
    assert!(
        !bounds(cx, "usage-budget-amount").intersects(&bounds(cx, "usage-budget-of")),
        "the amount and \"of $10 budget\" overlap"
    );
    let captions = ["usage-budget-start", "usage-budget-left", "usage-budget-resets"].map(|s| bounds(cx, s));
    for pair in captions.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(
            inside(a, budget) && inside(b, budget),
            "a caption runs out of the budget column"
        );
        let same_line = a.top() == b.top();
        assert!(
            if same_line {
                b.left() - a.right() >= px(12.)
            } else {
                b.top() >= a.bottom()
            },
            "two captions touch: {a:?} {b:?}"
        );
    }
}

/// The head keeps "Nexus Labs · Dec 1 – Dec 9, UTC" on one line, beside the range or above it.
fn assert_head_apart(cx: &mut VisualTestContext) {
    let subtitle = bounds(cx, "usage-subtitle");
    let range = bounds(cx, "usage-range");
    assert!(subtitle.size.height < px(24.), "the subtitle wraps: {subtitle:?}");
    assert!(
        !bounds(cx, "usage-title").intersects(&range),
        "the title and the range overlap"
    );
}

#[gpui_kit::test]
fn exact_spend_fits_the_compact_budget_legend_and_team_cell(cx: &mut TestAppContext) {
    let cx = with_spend(400., 0.002814, cx);
    assert_budget_text_apart(cx);
    let label = "$0.002814";
    for (selector, size) in [("usage-legend-spent-0", 12.), ("usage-team-spent-0", 13.)] {
        let width = cx.update(|window, _| {
            let run = window.text_style().to_run(label.len());
            window
                .text_system()
                .shape_line(label.into(), px(size), &[run], None)
                .width
        });
        let cell = bounds(cx, selector);
        assert!(width <= cell.size.width + px(1.), "{selector} clips {label}: {cell:?}");
    }
}

#[gpui_kit::test]
fn team_spend_and_top_movers_keep_separate_columns_or_stack(cx: &mut TestAppContext) {
    let (root, cx, _gateway) = with_teams_root(588., cx);
    let page = root.read_with(cx, |root, _| root.0.clone());
    for caps in [false, true, false, true] {
        page.update(cx, |page, cx| {
            page.me = Load::Ready(super::Me {
                permissions: if caps {
                    vec!["budgets.manage".into()]
                } else {
                    Vec::new()
                },
                personal: false,
            });
            cx.notify();
        });
        for width in [588., 540., 400., 920., 896., 588.] {
            root.update(cx, |root, cx| {
                root.1 = width;
                cx.notify();
            });
            draw(cx);
            let team = bounds(cx, "usage-team-table");
            let movers = bounds(cx, "usage-top-movers");
            let identity = bounds(cx, "usage-team-name-0");
            let spent = bounds(cx, "usage-team-spent-0");
            assert!(identity.size.width >= px(140.), "{width} caps={caps}: {identity:?}");
            assert!(inside(identity, team) && inside(spent, team) && !identity.intersects(&spent));
            assert!(close(bounds(cx, "usage-team-heading").left(), identity.left()));
            assert!(close(bounds(cx, "usage-team-spent-heading").right(), spent.right()));
            assert_eq!(cx.debug_bounds("usage-team-cap-heading").is_some(), caps);
            assert_eq!(cx.debug_bounds("usage-team-cap-0").is_some(), caps);
            if caps {
                let cap = bounds(cx, "usage-team-cap-0");
                let meter = bounds(cx, "usage-team-cap-meter-0");
                let text = bounds(cx, "usage-team-cap-text-0");
                assert!(inside(cap, team) && !cap.intersects(&spent));
                assert!(inside(meter, cap) && inside(text, cap));
                assert!(!meter.intersects(&text) && meter.right() <= text.left() + px(0.5));
                assert!(meter.size.width > px(0.) && text.size.width > px(0.));
                assert!(close(bounds(cx, "usage-team-cap-heading").left(), cap.left()));
            }
            for &(mover_sel, label_sel, delta_sel, ratio_sel) in &MOVER_SELECTORS {
                let mover = bounds(cx, mover_sel);
                let label = bounds(cx, label_sel);
                let delta = bounds(cx, delta_sel);
                let ratio = bounds(cx, ratio_sel);
                assert!(inside(mover, movers), "{width} caps={caps}: {mover_sel} leaves movers");
                assert!(inside(label, mover) && inside(delta, mover) && inside(ratio, mover));
                assert!(!label.intersects(&delta) && label.right() <= delta.left() + px(0.5));
                assert!(delta.size.width > px(0.) && ratio.size.width > px(0.));
            }
            assert!(!team.intersects(&movers) && inside(movers, bounds(cx, "usage-column")));
            if width <= 588. {
                assert!(movers.top() >= team.bottom(), "{width}: movers must stack");
            } else if !caps {
                assert!(movers.left() >= team.right(), "{width}: use the spare width");
            }
        }
    }
}

#[gpui_kit::test]
fn empty_team_and_mover_reports_leave_no_populated_rows(cx: &mut TestAppContext) {
    let (root, cx, _gateway) = with_teams_root(588., cx);
    let page = root.read_with(cx, |root, _| root.0.clone());
    page.update(cx, |page, cx| {
        page.me = Load::Ready(super::Me {
            permissions: vec!["budgets.manage".into()],
            personal: false,
        });
        let empty = report_with(0., json!([]));
        page.now = Load::Ready(empty.clone());
        page.before = Load::Ready(empty.clone());
        page.now_other = Load::Ready(empty.clone());
        page.before_other = Load::Ready(empty);
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("usage-team-table").is_some());
    assert!(cx.debug_bounds("usage-top-movers").is_some());
    assert!(cx.debug_bounds("usage-team-name-0").is_none());
    assert!(cx.debug_bounds("usage-team-cap-0").is_none());
    assert!(cx.debug_bounds("usage-mover-0").is_none());
}

#[gpui_kit::test]
fn a_wide_budget_panel_sits_beside_its_figures(cx: &mut TestAppContext) {
    let cx = overview(950., cx);
    let budget = bounds(cx, "usage-budget");
    let figures = bounds(cx, "usage-figures");
    assert!(
        figures.left() >= budget.right() - px(1.),
        "the figures sit right of the budget"
    );
    assert_eq!(figures.top(), budget.top(), "the two columns share the row");
    assert!(budget.size.width > px(500.), "the budget takes the spare width");
    assert_budget_text_apart(cx);
    // At this width everything fits on one line.
    let captions = ["usage-budget-start", "usage-budget-left", "usage-budget-resets"].map(|s| bounds(cx, s));
    assert!(
        captions.iter().all(|c| c.top() == captions[0].top()),
        "the captions share one line"
    );
    let (amount, of) = (bounds(cx, "usage-budget-amount"), bounds(cx, "usage-budget-of"));
    assert!(
        of.left() >= amount.right() && of.top() < amount.bottom(),
        "\"of $10 budget\" sits beside the amount"
    );
    assert_head_apart(cx);
    assert!(
        bounds(cx, "usage-range").top() < bounds(cx, "usage-subtitle").bottom(),
        "the range sits beside the title"
    );
}

#[gpui_kit::test]
fn a_narrow_budget_panel_stacks_its_figures_under_it(cx: &mut TestAppContext) {
    let cx = overview(600., cx);
    let budget = bounds(cx, "usage-budget");
    let figures = bounds(cx, "usage-figures");
    assert!(
        figures.top() >= budget.bottom() - px(1.),
        "the figures sit under the budget"
    );
    assert_eq!(
        figures.size.width, budget.size.width,
        "the stacked figures fill the card"
    );
    assert_budget_text_apart(cx);
    assert_head_apart(cx);
}

#[gpui_kit::test]
fn a_very_narrow_page_wraps_the_budget_text(cx: &mut TestAppContext) {
    // About the width of the settings content beside an open sidebar on a laptop.
    let cx = overview(400., cx);
    assert_budget_text_apart(cx);
    assert_head_apart(cx);
    let subtitle = bounds(cx, "usage-subtitle");
    assert!(
        bounds(cx, "usage-range").top() >= subtitle.bottom(),
        "the range takes a row of its own under the title"
    );
}

fn assert_metrics_follow_the_open_hierarchy(cx: &mut VisualTestContext) {
    let summary = bounds(cx, "usage-summary");
    let budget = bounds(cx, "usage-budget");
    let figures = bounds(cx, "usage-figures");
    assert!(
        inside(budget, summary),
        "the primary budget runs out of the summary card"
    );
    assert!(inside(figures, summary), "the metrics run out of the summary card");
    assert!(!budget.intersects(&figures), "the primary budget and metrics overlap");
    assert_budget_text_apart(cx);
    let mut measure = |ids: [&'static str; 4]| ids.map(|id| bounds(cx, id));
    let cells = measure(["usage-metric-0", "usage-metric-1", "usage-metric-2", "usage-metric-3"]);
    let labels = measure([
        "usage-metric-label-0",
        "usage-metric-label-1",
        "usage-metric-label-2",
        "usage-metric-label-3",
    ]);
    let values = measure([
        "usage-metric-value-0",
        "usage-metric-value-1",
        "usage-metric-value-2",
        "usage-metric-value-3",
    ]);
    let notes = measure([
        "usage-metric-note-0",
        "usage-metric-note-1",
        "usage-metric-note-2",
        "usage-metric-note-3",
    ]);
    let label_texts = ["Calls", "Active people", "At their limit", "Stopped by limits"];
    let note_texts = ["0%", "with an agent session", "", "4 calls"];
    for ix in 0..4 {
        let (cell, label, value, note) = (cells[ix], labels[ix], values[ix], notes[ix]);
        assert!(inside(cell, figures) && close(cell.size.width, cells[0].size.width));
        assert!([label, value, note].iter().all(|part| inside(*part, cell)));
        assert!(
            value.top() >= label.bottom() - px(0.5),
            "metric {ix} needs a separate value line"
        );
        assert!(
            note.top() >= value.bottom() - px(0.5),
            "metric {ix} needs a separate note line"
        );
        assert!(close(label.left(), value.left()) && close(value.left(), note.left()));
        assert!(shaped_width(cx, label_texts[ix], 12.) <= label.size.width + px(1.));
        if !note_texts[ix].is_empty() {
            assert!(
                shaped_width(cx, note_texts[ix], 13.) <= note.size.width + px(1.),
                "metric note {ix} must fit"
            );
        }
    }
    for row in cells.as_chunks::<2>().0 {
        assert!(close(row[0].top(), row[1].top()));
        assert!(row[1].left() >= row[0].right() - px(0.5));
    }
    for col in 0..2 {
        assert!(close(cells[col].left(), cells[col + 2].left()));
        assert!(close(values[col].left(), values[col + 2].left()));
        assert!(cells[col + 2].top() >= cells[col].bottom() - px(0.5));
    }
}

#[gpui_kit::test]
fn summary_metrics_follow_the_open_hierarchy_at_a_compact_width(cx: &mut TestAppContext) {
    let cx = with_spend(400., 0.002814, cx);
    assert_metrics_follow_the_open_hierarchy(cx);
}

#[gpui_kit::test]
fn summary_metrics_follow_the_open_hierarchy_at_a_wide_width(cx: &mut TestAppContext) {
    let cx = with_spend(950., 0.002814, cx);
    assert_metrics_follow_the_open_hierarchy(cx);
}

#[gpui_kit::test]
fn metric_semantics_stay_unchanged(cx: &mut TestAppContext) {
    let (root, _) = with_spend_root(400., 0.002814, cx);
    let rows = root.read_with(cx, |root, cx| root.0.read_with(cx, |page, _| page.metric_rows()));
    assert_eq!(
        rows,
        vec![
            ("Calls".to_string(), "218".to_string(), "0%".to_string()),
            (
                "Active people".to_string(),
                "…".to_string(),
                "with an agent session".to_string()
            ),
            ("At their limit".to_string(), "0".to_string(), String::new()),
            (
                "Stopped by limits".to_string(),
                "$6.17".to_string(),
                "4 calls".to_string()
            ),
        ],
    );
}

#[gpui_kit::test]
fn missing_session_stats_leave_one_full_width_metric(cx: &mut TestAppContext) {
    let (root, cx) = with_spend_root(540., 0.002814, cx);
    let page = root.read_with(cx, |root, _| root.0.clone());
    page.update(cx, |page, cx| {
        page.org.sessions = Load::Ready(None);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("usage-metric-3").is_none());
    let last = bounds(cx, "usage-metric-2");
    assert!(close(last.left(), bounds(cx, "usage-metric-0").left()));
    assert!(
        close(last.right(), bounds(cx, "usage-metric-1").right()),
        "last metric fills its row"
    );
}

#[gpui_kit::test]
fn a_long_amount_stays_in_its_metric_at_high_zoom(cx: &mut TestAppContext) {
    let (root, cx) = with_spend_root(296., 0.002814, cx);
    let page = root.read_with(cx, |root, _| root.0.clone());
    page.update(cx, |page, cx| {
        page.now = Load::Ready(
            Report::parse(&json!({"scope":"org","totals":{
                "overspendPrevented":{"calls":4,"amountUsd":987654321.12}
            }}))
            .unwrap(),
        );
        assert_eq!(page.metric_rows()[3].1, "$987,654,321.12");
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let value = bounds(cx, "usage-metric-value-3");
    let needed = shaped_width(cx, "$987,654,321.12", 20.);
    assert!(inside(value, bounds(cx, "usage-metric-3")));
    assert!(
        value.size.width >= needed || value.size.height >= px(52.),
        "amount {needed:?} in {value:?}"
    );
    assert!(value.bottom() <= bounds(cx, "usage-metric-note-3").top());
}
