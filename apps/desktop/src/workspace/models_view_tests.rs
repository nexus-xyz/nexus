use super::{CatalogModel, View};
use crate::workspace::gateway_chat::tests::{Probe, fixture};
use gpui_kit::{Focusable, TestAppContext, px, size};
use serde_json::json;

#[gpui_kit::test]
fn the_catalog_stacks_the_id_before_it_crowds_the_name_or_prices(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx) = fixture(cx, &Probe::new());
    let model = CatalogModel::from_json(&json!({
        "id": "example/long-name-with-a-version-and-a-region",
        "name": "A model with a long descriptive name",
        "owned_by": "example", "status": "supported", "allowed": false,
        "context_window": 200000, "pricing": {"input": 0.25, "output": null}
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
        let output = cx.debug_bounds("models-output").expect("missing price placeholder");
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
        "context_window":200000, "pricing":{"input":0.125,"output":null}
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
        "context_window": 200000, "pricing": {"input": 0.125, "output": null}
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
        "status": "supported", "context_window": 128000,
        "pricing": {"input": 1.0, "output": 2.0}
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
