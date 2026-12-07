//! The Artifacts tab lists the session's artifacts while none is open (`artifact_list.rs`).

// Not `super::*`: GPUI Kit's glob brings its own `test` attribute.
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::{Item, items, matching};
use crate::code::Block;
use crate::gateway::ChatText;
use crate::workspace::artifact_switcher::SessionArtifact;
use crate::workspace::code_view::CodeView;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::side_pane::Tool;
use crate::workspace::{View, Workspace};

fn page_block(id: &str, title: &str, seq: i64) -> Block {
    Block::Page {
        page_id: id.into(),
        title: Some(title.into()),
        turn: 1,
        seq,
        written: true,
    }
}

fn page(id: &str, title: &str) -> SessionArtifact {
    SessionArtifact::Page {
        id: id.into(),
        title: title.into(),
        format: None,
        version: None,
    }
}

#[test]
fn the_filter_matches_titles_and_kinds_in_any_case() {
    let rows = vec![
        page("pag_a", "Launch plan"),
        page("pag_b", "Pricing table"),
        SessionArtifact::Media {
            path: ".nexus/artifacts/login.png".into(),
        },
    ];
    assert_eq!(matching(&rows, ""), vec![0, 1, 2]);
    assert_eq!(matching(&rows, "  "), vec![0, 1, 2], "blank is no filter");
    assert_eq!(matching(&rows, "PLAN"), vec![0]);
    assert_eq!(matching(&rows, "login"), vec![2], "a file by its name");
    assert_eq!(matching(&rows, "image"), vec![2], "and by its kind");
    assert!(matching(&rows, "roadmap").is_empty());
}

#[test]
fn each_kind_has_its_heading_and_filtering_counts_what_is_left() {
    let rows = vec![
        page("pag_a", "Launch plan"),
        page("pag_b", "Pricing table"),
        SessionArtifact::Media {
            path: ".nexus/artifacts/plan.png".into(),
        },
    ];
    assert_eq!(
        items(&rows, &[0, 1, 2], false),
        vec![
            Item::Heading("Pages · 2".into()),
            Item::Row(0),
            Item::Row(1),
            Item::Heading("Images and videos · 1".into()),
            Item::Row(2),
        ]
    );
    // "plan" leaves one page and the image: the cursor's indexes are into the matches.
    assert_eq!(
        items(&rows, &[0, 2], true),
        vec![
            Item::Heading("Pages · 1 of 2".into()),
            Item::Row(0),
            Item::Heading("Images and videos · 1 of 1".into()),
            Item::Row(1),
        ]
    );
    assert_eq!(
        items(&rows, &[1], true),
        vec![Item::Heading("Pages · 1 of 2".into()), Item::Row(0)],
        "a kind with nothing left has no heading"
    );
}

fn workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let gateway: std::sync::Arc<dyn crate::backend::Backend> = std::sync::Arc::new(gateway);
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        Workspace::with_machine_source(gateway, events, arrivals, false, MachineSource::isolated(), window, cx)
    });
    workspace.update(cx, |workspace, _| workspace.auth = crate::workspace::Auth::SignedIn);
    (workspace, cx)
}

/// Show session `id` with `blocks`, and let the Workbench follow it.
fn show_session(workspace: &Entity<Workspace>, id: &str, blocks: Vec<Block>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        let mut view = CodeView::new(id.into(), window, cx);
        view.blocks = blocks;
        workspace.view = View::Code(view);
        workspace.sync_side(window, cx);
    });
}

fn listed(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .side
            .artifact_list
            .as_ref()
            .filter(|slot| slot.has_rows)
            .map(|slot| {
                slot.list
                    .read(cx)
                    .shown_keys()
                    .into_iter()
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    })
}

#[gpui_kit::test]
fn a_session_lists_its_own_artifacts_while_none_is_open(cx: &mut TestAppContext) {
    let (workspace, cx) = workspace(cx);
    show_session(
        &workspace,
        "a",
        vec![page_block("pag_a", "Plan", 1), page_block("pag_b", "Pricing", 2)],
        cx,
    );
    assert_eq!(listed(&workspace, cx), ["pag_b", "pag_a"], "newest first");
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.side.lists_artifacts()),
        "the Artifacts tab shows with no artifact open"
    );

    show_session(&workspace, "b", vec![Block::Text("Hello".into())], cx);
    assert!(listed(&workspace, cx).is_empty(), "B made nothing: not A's list");
    assert!(!workspace.read_with(cx, |workspace, _| workspace.side.lists_artifacts()));
}

#[gpui_kit::test]
fn the_list_grows_as_the_session_writes(cx: &mut TestAppContext) {
    let (workspace, cx) = workspace(cx);
    show_session(&workspace, "a", vec![page_block("pag_a", "Plan", 1)], cx);
    workspace.update_in(cx, |workspace, window, cx| {
        if let View::Code(view) = &mut workspace.view {
            view.blocks.push(page_block("pag_c", "Roadmap", 3));
        }
        workspace.sync_side(window, cx);
    });
    assert_eq!(listed(&workspace, cx), ["pag_c", "pag_a"]);
}

/// The Artifacts tab on show, and whether it is on its empty state.
fn artifacts_tab(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (bool, bool) {
    workspace.read_with(cx, |workspace, _| {
        (
            workspace.side.showing(Tool::Artifacts),
            workspace.shows_empty_artifacts(),
        )
    })
}

#[gpui_kit::test]
fn a_session_that_made_nothing_still_offers_its_artifacts_on_their_empty_state(cx: &mut TestAppContext) {
    let (workspace, cx) = workspace(cx);
    show_session(&workspace, "b", vec![Block::Text("Hello".into())], cx);
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.offers_empty_artifacts()),
        "the overview, + and the tab's key offer Artifacts"
    );
    assert_eq!(
        artifacts_tab(&workspace, cx),
        (false, false),
        "it does not open on its own"
    );

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.pick_tool(Tool::Artifacts, window, cx)
    });
    assert_eq!(
        artifacts_tab(&workspace, cx),
        (true, true),
        "picked: its empty state, not another tool"
    );

    // Drawn as the design's L4: the 40px tile, then the title, the line and the link, each under the one before.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1920.), gpui_kit::px(1080.)));
    cx.run_until_parked();
    let tile = cx
        .debug_bounds("artifacts-empty-tile")
        .expect("the empty state draws its tile");
    assert_eq!((f32::from(tile.size.width), f32::from(tile.size.height)), (40., 40.));
    let link = cx
        .debug_bounds("artifacts-empty-library")
        .expect("and its link to every artifact");
    assert!(link.top() > tile.bottom(), "the link sits under the tile");
    let centre = |bounds: gpui_kit::Bounds<gpui_kit::Pixels>| f32::from(bounds.center().x);
    assert!((centre(tile) - centre(link)).abs() < 1., "both centred in the tab");

    // The first artifact the session makes replaces the empty state with the list.
    workspace.update_in(cx, |workspace, window, cx| {
        if let View::Code(view) = &mut workspace.view {
            view.blocks.push(page_block("pag_a", "Plan", 2));
        }
        workspace.sync_side(window, cx);
    });
    assert_eq!(artifacts_tab(&workspace, cx), (true, false));
    assert_eq!(listed(&workspace, cx), ["pag_a"]);

    // Another session that made nothing: the tab was not opened there, so it gives way.
    show_session(&workspace, "c", vec![Block::Text("Hi".into())], cx);
    assert_eq!(artifacts_tab(&workspace, cx), (false, false));
}

#[gpui_kit::test]
fn back_from_an_artifact_shows_the_list_on_its_row(cx: &mut TestAppContext) {
    let (workspace, cx) = workspace(cx);
    show_session(
        &workspace,
        "a",
        vec![page_block("pag_a", "Plan", 1), page_block("pag_b", "Pricing", 2)],
        cx,
    );
    workspace.update(cx, |workspace, cx| {
        workspace.open_chat_text(
            ChatText {
                title: "Plan".into(),
                markdown: "# Plan".into(),
                path: "/artifacts/plan".into(),
            },
            cx,
        )
    });
    assert!(workspace.read_with(cx, |workspace, _| workspace.has_artifact_list_back()));

    workspace.update_in(cx, |workspace, window, cx| workspace.show_artifact_list(window, cx));
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.shown_artifact_title().map(str::to_string)),
        None,
        "the artifact closed"
    );
    assert_eq!(listed(&workspace, cx), ["pag_b", "pag_a"], "and the list shows");

    // The keys land on the row the person came back from.
    let cursor = workspace.update(cx, |workspace, cx| {
        let list = workspace.side.artifact_list.as_ref().expect("the list").list.clone();
        list.update(cx, |list, cx| {
            list.select("pag_a", cx);
            list.cursor_key().map(str::to_string)
        })
    });
    assert_eq!(cursor.as_deref(), Some("pag_a"));
}
