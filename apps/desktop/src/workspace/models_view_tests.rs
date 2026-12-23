use super::{CatalogModel, View, catalog_count, group_catalog, model_tags};
use crate::workspace::gateway_chat::tests::{Probe, fixture};
use gpui_kit::{Focusable, Modifiers, TestAppContext, point, px, size};
use serde_json::json;

#[gpui_kit::test]
fn the_catalog_stacks_the_id_before_it_crowds_the_name_or_prices(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let model = CatalogModel::from_json(&json!({
        "id": "example/long-name-with-a-version-and-a-region",
        "name": "A model with a long descriptive name",
        "owned_by": "example", "status": "supported", "allowed": false,
        "surfaces": ["chat"], "context_window": 200000,
        "pricing": {"input": 0.25, "output": 2.0, "unit": "USD per million tokens"}
    }))
    .unwrap();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(vec![model]);
        workspace.set_view(View::Models, cx);
    });
    let sidebar = workspace.read_with(cx, |workspace, _| workspace.sidebar_room());
    for (width, stacked) in [
        (860., true),
        (sidebar + 392., true),
        (sidebar + 559., true),
        (sidebar + 560., true),
        (sidebar + 831., true),
        (sidebar + 832., false),
        (1440., false),
        (860., true),
    ] {
        cx.simulate_resize(size(px(width), px(850.)));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        let row = cx
            .debug_bounds("models-row-example/long-name-with-a-version-and-a-region")
            .unwrap();
        let heading = cx.debug_bounds("models-heading").expect("Model heading");
        let name = cx.debug_bounds("models-identity").expect("name and maker");
        let id = cx.debug_bounds("models-id").expect("model id");
        let price_heading = cx.debug_bounds("models-input-heading").expect("input heading");
        let input = cx.debug_bounds("models-input").expect("input price");
        let output = cx.debug_bounds("models-output").expect("output price");
        let title = cx.debug_bounds("models-name").expect("model name");
        let context = cx.debug_bounds("models-context").expect("context");
        assert!(title.size.width >= px(120.) && title.right() <= name.right());
        assert!(context.left() >= output.right() && context.right() <= row.right());
        assert_eq!(
            cx.debug_bounds("models-output-heading").unwrap().right(),
            output.right()
        );
        assert_eq!(
            cx.debug_bounds("models-context-heading").unwrap().right(),
            context.right()
        );
        assert!(
            heading.size.height < px(24.),
            "Model must stay on one line: {heading:?}"
        );
        assert!(name.size.width >= px(220.), "identity at {width}: {name:?}");
        assert_eq!(heading.left(), name.left());
        assert_eq!(price_heading.right(), input.right());
        assert!(input.size.width >= px(56.) && output.size.width >= px(56.));
        if input.top() >= id.bottom() {
            assert!(stacked && input.left() >= name.left() && output.right() <= id.right().max(name.right()));
        } else {
            assert!(name.right() <= input.left() && id.right() <= input.left());
        }
        assert!(input.right() <= output.left() && output.right() <= px(width));
        if stacked {
            assert!(name.bottom() <= id.top());
            assert_eq!(name.left(), id.left());
        } else {
            assert!(name.right() <= id.left());
            assert!(id.top() < name.bottom());
        }
    }
}

#[gpui_kit::test]
fn zoomed_model_prices_stay_with_their_labels_inside_the_row(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let model = CatalogModel::from_json(&json!({
        "id":"example/model", "name":"Example model", "owned_by":"example", "status":"supported",
        "surfaces":["chat"], "context_window":200000,
        "pricing":{"input":0.125,"output":2.0,"unit":"USD per million tokens"}
    }))
    .unwrap();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(vec![model]);
        workspace.set_view(View::Models, cx);
    });
    // 860 px at 150% and 200% with the default sidebar. Do not change the process-wide zoom.
    let sidebar = workspace.read_with(cx, |w, _| w.sidebar_room());
    for pane in [301., 158., 301.] {
        cx.simulate_resize(size(px(sidebar + pane), px(1400.)));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        let row = cx.debug_bounds("models-row-example/model").expect("catalog row");
        let input = cx.debug_bounds("models-input").expect("input");
        let output = cx.debug_bounds("models-output").expect("output");
        let context = cx.debug_bounds("models-context").expect("context");
        for cell in [input, output, context] {
            assert!(
                cell.left() >= row.left() && cell.right() <= row.right(),
                "{cell:?} outside {row:?}"
            );
        }
        assert!(context.top() >= input.bottom(), "label each value at {pane}");
        {
            for (label, value) in [
                ("models-input-heading", input),
                ("models-output-heading", output),
                ("models-context-heading", context),
            ] {
                let heading = cx.debug_bounds(label).expect("price label");
                assert!(
                    heading.top() >= row.top()
                        && heading.bottom() <= value.bottom()
                        && heading.left() >= row.left()
                        && heading.right() <= value.left(),
                    "label separated from price at {pane}: {heading:?} {row:?}"
                );
            }
        }
        assert!(cx.debug_bounds("models-identity").unwrap().size.width >= px(120.));
    }
}

#[gpui_kit::test]
fn a_fifty_four_pixel_pane_keeps_every_row_part_inside_its_row(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let model = CatalogModel::from_json(&json!({
        "id": "example/long-name-with-a-version-and-a-region",
        "name": "A model with a long descriptive name",
        "owned_by": "example", "status": "supported", "allowed": false,
        "surfaces": ["chat"], "context_window": 200000,
        "pricing": {"input": 0.125, "output": 2.0, "unit": "USD per million tokens"}
    }))
    .unwrap();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(vec![model]);
        workspace.set_view(View::Models, cx);
    });
    let sidebar = workspace.read_with(cx, |workspace, _| workspace.sidebar_room());
    cx.simulate_resize(size(px(sidebar + 54.), px(1400.)));
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let pane = cx.debug_bounds("models-pane").expect("models pane");
    assert!(
        pane.size.width >= px(53.) && pane.size.width <= px(55.),
        "the effective pane is 54 px: {pane:?}"
    );
    assert!(workspace.read_with(cx, |workspace, _| workspace.models_page.stacked_prices));
    let row = cx
        .debug_bounds("models-row-example/long-name-with-a-version-and-a-region")
        .expect("catalog row");
    let mut parts = vec![
        ("identity", cx.debug_bounds("models-identity").expect("identity")),
        ("name", cx.debug_bounds("models-name").expect("name")),
        ("id", cx.debug_bounds("models-id").expect("id")),
        (
            "status",
            cx.debug_bounds("models-status-example/long-name-with-a-version-and-a-region")
                .expect("status"),
        ),
        (
            "maker",
            cx.debug_bounds("models-sub-example/long-name-with-a-version-and-a-region")
                .expect("maker"),
        ),
    ];
    for (label, value) in [
        ("models-input-heading", "models-input"),
        ("models-output-heading", "models-output"),
        ("models-context-heading", "models-context"),
    ] {
        let heading = cx.debug_bounds(label).expect("price label");
        let bounds = cx.debug_bounds(value).expect("price");
        assert!(
            heading.bottom() <= bounds.top(),
            "{label} wraps above its value at 54 px: {heading:?} {bounds:?}"
        );
        parts.push((label, heading));
        parts.push((value, bounds));
    }
    for (part, bounds) in parts {
        assert!(
            bounds.left() >= row.left() && bounds.right() <= row.right(),
            "{part} overflows the row at 54 px: {bounds:?} in {row:?}"
        );
        assert!(
            bounds.size.width > px(0.) && bounds.size.height > px(0.),
            "{part} stays visible: {bounds:?}"
        );
    }
}

#[gpui_kit::test]
fn threshold_changes_keep_search_focus_and_hysteresis(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let model = CatalogModel::from_json(&json!({
        "id": "example/searchable", "name": "Searchable model", "owned_by": "example",
        "status": "supported", "surfaces": ["chat"], "context_window": 128000,
        "pricing": {"input": 1.0, "output": 2.0, "unit": "USD per million tokens"}
    }))
    .unwrap();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(vec![model]);
        workspace.set_view(View::Models, cx);
        workspace.models_page.search.update(cx, |state, cx| {
            state.set_value("searchable", window, cx);
            state.focus(window, cx);
        });
        workspace.models_page.query = "searchable".into();
    });
    let sidebar = workspace.read_with(cx, |workspace, _| workspace.sidebar_room());
    for (pane, stacked) in [(327., true), (331., true), (333., false), (331., false), (327., true)] {
        cx.simulate_resize(size(px(sidebar + pane), px(900.)));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        assert_eq!(
            workspace.read_with(cx, |workspace, _| workspace.models_page.stacked_prices),
            stacked,
            "pane {pane}"
        );
        workspace.update_in(cx, |workspace, window, cx| {
            assert!(
                workspace
                    .models_page
                    .search
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window),
                "search keeps focus at pane {pane}"
            );
            assert_eq!(workspace.models_page.query, "searchable");
        });
        assert!(
            cx.debug_bounds("models-row-example/searchable").is_some(),
            "matching row stays visible at pane {pane}"
        );
    }
}

fn draw(cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

#[test]
fn catalog_groups_comparisons_reports_categories_and_counts_chat_models() {
    let unit = "USD per million tokens";
    let priced = || Some(json!({"input": 1.0, "output": 2.0, "unit": unit}));
    let record =
        |id: &str, status: &str, surfaces: &[&str], allowed: Option<bool>, pricing: Option<serde_json::Value>| {
            let mut value = json!({"id": id, "status": status, "surfaces": surfaces});
            if let Some(allowed) = allowed {
                value["allowed"] = json!(allowed);
            }
            if let Some(pricing) = pricing {
                value["pricing"] = pricing;
            }
            CatalogModel::from_json(&value).expect("fixture model")
        };
    let rows = [
        record("chat", "supported", &["chat"], Some(true), priced()),
        record("service", "supported", &["decisions"], Some(true), priced()),
        record("upcoming", "coming_soon", &[], None, None),
        record("unknown", "preview", &["chat"], None, priced()),
        record("missing", "supported", &["chat"], None, Some(json!({"input": 1.0}))),
        record("denied", "supported", &["chat"], Some(false), priced()),
    ];
    let groups = group_catalog(&rows.iter().collect::<Vec<_>>());
    let ids = |models: &[&CatalogModel]| models.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&groups.comparisons), vec!["chat", "denied"]);
    assert_eq!(ids(&groups.other), vec!["service", "upcoming", "unknown", "missing"]);
    assert_eq!(model_tags(&rows[1]), vec!["Service"]);
    assert_eq!(model_tags(&rows[2]), vec!["Coming soon"]);
    assert_eq!(model_tags(&rows[3]), vec!["Unknown"]);
    assert_eq!(model_tags(&rows[4]), vec!["Price unavailable"]);
    assert_eq!(model_tags(&rows[5]), vec!["Off by policy"]);
    assert_eq!(
        catalog_count(&[rows[0].clone(), rows[5].clone(), rows[1].clone()], false),
        "3 models, 1 available to you. Prices are dollars per million tokens."
    );
    assert!(!catalog_count(&[rows[3].clone()], false).contains("available to you"));
}

#[gpui_kit::test]
fn catalog_view_separates_services_unknown_and_upcoming_from_comparisons(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let unit = "USD per million tokens";
    let records = [
        json!({"id":"fixture/chat","name":"Alpha Chat","owned_by":"acme","status":"supported","surfaces":["chat"],"pricing":{"input":1.0,"output":2.0,"unit":unit}}),
        json!({"id":"fixture/service","name":"Service Fixture","owned_by":"acme","status":"supported","surfaces":["decisions"],"context_window":128000,"pricing":{"input":1.0,"output":2.0,"unit":unit}}),
        json!({"id":"fixture/upcoming","name":"Upcoming Fixture","owned_by":"acme","status":"coming_soon"}),
        json!({"id":"fixture/unknown","name":"Unknown Fixture","owned_by":"acme","status":"preview","surfaces":["chat"]}),
        json!({"id":"fixture/missing","name":"Missing Price Fixture","owned_by":"acme","status":"supported","surfaces":["chat"],"pricing":{"input":1.0}}),
        json!({"id":"fixture/denied","name":"Denied Fixture","owned_by":"acme","status":"supported","allowed":false,"surfaces":["chat"],"pricing":{"input":1.0,"output":2.0,"unit":unit}}),
    ];
    let models = records
        .into_iter()
        .map(|record| CatalogModel::from_json(&record).expect("fixture model"))
        .collect();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(models);
        workspace.set_view(View::Models, cx);
    });
    cx.simulate_resize(size(px(1440.), px(1200.)));
    draw(cx);
    let chat = cx.debug_bounds("models-row-fixture/chat").unwrap();
    let service = cx.debug_bounds("models-row-fixture/service").unwrap();
    let denied = cx.debug_bounds("models-row-fixture/denied").unwrap();
    assert!(chat.bottom() <= denied.top());
    assert!(denied.bottom() <= service.top(), "keep comparison rows together");
    assert!(cx.debug_bounds("models-other-context").is_some());
    assert!(cx.debug_bounds("models-tags-fixture/unknown").is_some());
    for (query, row) in [
        ("fixture/service", "models-row-fixture/service"),
        ("fixture/upcoming", "models-row-fixture/upcoming"),
        ("fixture/missing", "models-row-fixture/missing"),
    ] {
        workspace.update_in(cx, |workspace, _, cx| {
            workspace.models_page.query = query.to_string();
            cx.notify();
        });
        draw(cx);
        assert!(cx.debug_bounds(row).is_some(), "{query}");
        assert!(cx.debug_bounds("models-input").is_none(), "do not compare {query}");
        assert!(cx.debug_bounds("models-other-section").is_some());
    }
}

#[gpui_kit::test]
fn models_toolbar_aligns_controls_and_keeps_long_search_inside_at_860_and_1440(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let unit = "USD per million tokens";
    let rows = [
        json!({"id":"fixture/chat","name":"Alpha Chat","owned_by":"acme","provider":"acme","status":"supported","surfaces":["chat"],"context_window":128000,"pricing":{"input":1.0,"output":2.0,"unit":unit}}),
        json!({"id":"fixture/service","name":"Beta Service","owned_by":"acme","provider":"acme","status":"supported","surfaces":["decisions"],"context_window":128000,"pricing":{"input":1.0,"output":2.0,"unit":unit}}),
        json!({"id":"fixture/upcoming","name":"Gamma Upcoming","owned_by":"beta","provider":"beta","status":"coming_soon"}),
    ];
    let models = rows
        .into_iter()
        .map(|row| CatalogModel::from_json(&row).expect("fixture model"))
        .collect();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(models);
        workspace.set_view(View::Models, cx);
        workspace
            .models_page
            .search
            .update(cx, |state, cx| state.focus(window, cx));
    });
    let long_query = "no-matching-model-with-a-very-long-unbroken-name-".repeat(5);
    for width in [860., 1440.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        draw(cx);
        let pane = cx.debug_bounds("models-pane").expect("models pane");
        let header = cx.debug_bounds("models-header").expect("header");
        let title = cx.debug_bounds("models-title").expect("title");
        let count = cx.debug_bounds("models-count").expect("count");
        let toolbar = cx.debug_bounds("models-toolbar").expect("toolbar");
        let tabs = cx.debug_bounds("models-tabs").expect("tabs");
        let search = cx.debug_bounds("models-search").expect("search");
        let filters = cx.debug_bounds("models-filters").expect("filters");
        assert_eq!(title.left(), count.left());
        assert_eq!(title.left(), tabs.left());
        assert_eq!(title.left(), filters.left());
        assert_eq!(search.right(), filters.right());
        assert!(
            search.left() >= tabs.right(),
            "tabs and search crowd at {width}: {tabs:?} {search:?}"
        );
        assert!(tabs.top() >= toolbar.top() && search.top() >= toolbar.top());
        assert!(
            tabs.bottom() > search.top() && search.bottom() > tabs.top(),
            "toolbar wraps at {width}"
        );
        assert!(header.bottom() <= toolbar.top(), "header meets toolbar at {width}");
        assert!(count.bottom() <= toolbar.top());
        assert!(filters.top() >= toolbar.bottom(), "filters meet toolbar at {width}");
        for bounds in [header, toolbar, tabs, search, filters] {
            assert!(
                bounds.left() >= pane.left() && bounds.right() <= pane.right(),
                "{bounds:?} outside {pane:?}"
            );
        }
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.models_page.search.update(cx, |state, cx| {
                state.set_value(long_query.clone(), window, cx);
                state.focus(window, cx);
            });
            workspace.models_page.query = long_query.clone();
            cx.notify();
        });
        draw(cx);
        let search = cx.debug_bounds("models-search").expect("search with long query");
        let filters = cx.debug_bounds("models-filters").expect("filters with long query");
        let message = cx.debug_bounds("models-message-title").expect("empty result title");
        assert_eq!(search.right(), filters.right());
        assert!(search.left() >= tabs.left());
        assert!(message.left() >= title.left() && message.right() <= filters.right());
        assert!(message.size.width > px(0.) && message.size.height > px(0.));
        workspace.update_in(cx, |workspace, window, cx| {
            assert!(
                workspace
                    .models_page
                    .search
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window),
                "long search keeps focus at {width}"
            );
            workspace
                .models_page
                .search
                .update(cx, |state, cx| state.set_value("", window, cx));
            workspace.models_page.query.clear();
            cx.notify();
        });
        draw(cx);
    }
}

#[gpui_kit::test]
fn category_and_provider_filters_keep_the_toolbar_aligned_and_scrollable(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let unit = "USD per million tokens";
    let makers = ["acme", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel"];
    let mut models: Vec<CatalogModel> = makers
        .iter()
        .map(|maker| {
            CatalogModel::from_json(&json!({
                "id": format!("fixture/chat-{maker}"), "name": format!("Model {maker}"),
                "owned_by": maker, "provider": maker, "status": "supported", "surfaces": ["chat"],
                "context_window": 128000,
                "pricing": {"input": 1.0, "output": 2.0, "unit": unit}
            }))
            .expect("fixture model")
        })
        .collect();
    models.push(
        CatalogModel::from_json(&json!({
            "id": "fixture/service", "name": "Service Fixture", "owned_by": "acme", "provider": "acme",
            "status": "supported", "surfaces": ["decisions"], "context_window": 128000,
            "pricing": {"input": 1.0, "output": 2.0, "unit": unit}
        }))
        .unwrap(),
    );
    models.push(
        CatalogModel::from_json(&json!({
            "id": "fixture/upcoming", "name": "Upcoming Fixture", "owned_by": "bravo", "provider": "bravo",
            "status": "coming_soon"
        }))
        .unwrap(),
    );
    let providers = crate::catalog::parse_providers(&json!({
        "data": makers
            .iter()
            .map(|maker| json!({"id": maker, "name": maker, "status": "active"}))
            .collect::<Vec<_>>()
    }));
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.open = true;
        workspace.models_page.models = Some(models);
        workspace.models_page.providers = Some(Ok(providers));
        workspace.set_view(View::Models, cx);
    });
    cx.simulate_resize(size(px(860.), px(1200.)));
    draw(cx);
    let filters = cx.debug_bounds("models-filters").expect("filters");
    let makers = cx.debug_bounds("models-makers").expect("maker strip");
    assert!(makers.left() >= filters.left() && makers.right() <= filters.right());
    assert!(
        cx.debug_bounds("models-other-section").is_some(),
        "category section stays with the toolbar"
    );
    assert!(cx.debug_bounds("models-tags-fixture/service").is_some());
    assert!(cx.debug_bounds("models-tags-fixture/upcoming").is_some());
    workspace.update_in(cx, |workspace, _, cx| {
        let max = workspace.models_page.makers_scroll.max_offset().x;
        assert!(max > px(0.), "maker strip must scroll instead of clipping: {max:?}");
        workspace.models_page.makers_scroll.set_offset(point(-max, px(0.)));
        cx.notify();
    });
    draw(cx);
    let last = cx.debug_bounds("models-maker-hotel").expect("last maker chip");
    let filters = cx.debug_bounds("models-filters").expect("filters after scroll");
    assert!(
        last.left() >= filters.left() && last.right() <= filters.right(),
        "{last:?} in {filters:?}"
    );
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.models_page.makers_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    draw(cx);
    let acme = cx.debug_bounds("models-maker-acme").expect("acme chip");
    cx.simulate_click(acme.center(), Modifiers::none());
    draw(cx);
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.models_page.maker.clone()),
        Some("acme".into())
    );
    assert!(cx.debug_bounds("models-row-fixture/chat-acme").is_some());
    assert!(cx.debug_bounds("models-row-fixture/chat-bravo").is_none());
    let all = cx.debug_bounds("models-maker-all").expect("all chip");
    cx.simulate_click(all.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("models-row-fixture/chat-bravo").is_some());
    let providers_tab = cx.debug_bounds("models-tab-Providers").expect("providers tab");
    cx.simulate_click(providers_tab.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("models-search").is_none());
    assert!(cx.debug_bounds("models-filters").is_none());
    let title = cx.debug_bounds("models-title").expect("title on providers");
    let tabs = cx.debug_bounds("models-tabs").expect("tabs on providers");
    assert_eq!(title.left(), tabs.left());
    let catalog_tab = cx.debug_bounds("models-tab-Catalog").expect("catalog tab");
    cx.simulate_click(catalog_tab.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("models-search").is_some());
    assert!(cx.debug_bounds("models-filters").is_some());
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.models_page.models = Some(vec![]);
        cx.notify();
    });
    for width in [860., 1440.] {
        cx.simulate_resize(size(px(width), px(1000.)));
        draw(cx);
        let pane = cx.debug_bounds("models-pane").expect("models pane");
        let title = cx.debug_bounds("models-title").expect("title");
        let filters = cx.debug_bounds("models-filters").expect("filters");
        let message = cx.debug_bounds("models-message-title").expect("empty catalog title");
        assert_eq!(title.left(), filters.left());
        assert!(message.left() >= pane.left() && message.right() <= pane.right());
    }
}
