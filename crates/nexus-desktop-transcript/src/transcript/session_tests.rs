//! The session page's rows in a host: what opens when a person clicks, and what stays closed.

use core::prelude::v1::test;

use gpui_kit::base::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast as mdast};
use gpui_kit::component::text::TextViewState;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_session_types::event::{SessionAgent, WbEvent};
use serde_json::json;

use super::*;
use crate::read;

struct Page {
    blocks: Vec<Block>,
    state: RowState,
    list: TranscriptList,
}

#[derive(Clone, PartialEq)]
struct NoFiles;
impl MarkdownPlugin for NoFiles {
    fn name(&self) -> &str {
        "no-files"
    }

    fn parse(&self, _: &mdast::Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        None
    }
}

impl TranscriptHost for Page {
    type Files = NoFiles;
    const IDS: RowIds = crate::row_ids!("page");
    const SESSION: bool = true;

    fn blocks(&self) -> &[Block] {
        &self.blocks
    }
    fn state(&self) -> &RowState {
        &self.state
    }
    fn parts_mut(&mut self) -> (&[Block], &mut RowState, &mut TranscriptList) {
        (&self.blocks, &mut self.state, &mut self.list)
    }
    fn list(&self) -> &TranscriptList {
        &self.list
    }
    fn text(&self, _: usize) -> Option<Entity<TextViewState>> {
        None
    }
    fn files(&self, _: Palette) -> Option<NoFiles> {
        None
    }
    fn agent(&self, _: usize) -> SessionAgent {
        SessionAgent::Claude
    }
    fn running(&self, _: usize) -> bool {
        false
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark);
        sync(self, palette, 0, cx);
        let rows: Vec<AnyElement> = (0..self.blocks.len())
            .map(|ix| {
                let place = self.list.row(ix).expect("a row per block").0.clone();
                item(self, ix, &place, palette, cx)
            })
            .collect();
        div().w(px(700.)).children(rows)
    }
}

fn events(events: Vec<serde_json::Value>) -> Vec<Block> {
    let events = events
        .into_iter()
        .enumerate()
        .map(|(ix, event)| {
            let event: WbEvent = serde_json::from_value(event).expect("an event the log knows");
            (ix as i64 + 1, 1_000 * (ix as i64 + 1), event)
        })
        .collect::<Vec<_>>();
    read::blocks_at(events)
}

fn page(blocks: Vec<Block>, cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(gpui_kit::init);
    // A body takes its whole height at once, so a click lands where the row was drawn.
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = cx.add_window_view(|_, _| Page {
        blocks,
        state: RowState::default(),
        list: TranscriptList::default(),
    });
    draw(cx);
    cx
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(at, Modifiers::none());
    draw(cx);
}

fn shell(id: &str, parent: Option<&str>) -> Vec<serde_json::Value> {
    let output = (0..40).map(|line| format!("line {line}\n")).collect::<String>();
    let mut call =
        json!({ "kind": "tool", "id": id, "name": "Bash", "input": { "command": "seq 40" }, "summary": "seq 40" });
    let mut result = json!({ "kind": "toolResult", "id": id, "output": output, "isError": false, "truncated": false });
    if let Some(parent) = parent {
        call["parent"] = json!(parent);
        result["parent"] = json!(parent);
    }
    vec![call, result]
}

#[gpui_kit::test]
fn a_call_opens_to_its_output_and_then_to_all_of_it(cx: &mut TestAppContext) {
    let cx = page(events(shell("c1", None)), cx);
    assert!(cx.debug_bounds("show-all-0").is_none(), "a call starts closed");
    click("tool-row-0", cx);
    assert!(cx.debug_bounds("show-all-0").is_some(), "a long output is cut first");
    click("show-all-0", cx);
    assert!(cx.debug_bounds("show-all-0").is_none(), "the whole output shows");
}

#[gpui_kit::test]
fn what_a_sub_agent_did_shows_only_once_its_row_is_open(cx: &mut TestAppContext) {
    let mut log = vec![json!({
        "kind": "tool", "id": "a1", "name": "Task", "summary": "Read the routes",
        "input": { "description": "Read the routes", "prompt": "List every route" },
    })];
    log.extend(shell("c1", Some("a1")));
    let blocks = events(log);
    let step = blocks
        .iter()
        .position(|block| matches!(block.inner(), Block::Tool { .. }))
        .expect("the sub-agent's step");
    let selector: &'static str = Box::leak(format!("tool-row-{step}").into_boxed_str());
    let cx = page(blocks, cx);
    assert!(
        cx.debug_bounds(selector).is_none(),
        "a closed sub-agent hides its steps"
    );
    click("agent-a1", cx);
    assert!(cx.debug_bounds(selector).is_some(), "an open one shows them");
    click("agent-a1", cx);
    assert!(cx.debug_bounds(selector).is_none());
}
