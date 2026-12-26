//! The session page's rows in a host: what opens when a person clicks, and what stays closed.

use core::prelude::v1::test;

use gpui_kit::component::text::TextViewState;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_session_types::event::{SessionAgent, WbEvent};
use serde_json::json;

use super::*;
use crate::read;

struct Page {
    blocks: Vec<Block>,
    starts: Vec<i64>,
    state: RowState,
    list: TranscriptList,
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
    fn key(&self, ix: usize) -> i64 {
        self.starts[ix]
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

fn events(events: Vec<serde_json::Value>) -> (Vec<Block>, Vec<i64>) {
    let events = events
        .into_iter()
        .enumerate()
        .map(|(ix, event)| {
            let event: WbEvent = serde_json::from_value(event).expect("an event the log knows");
            (ix as i64 + 1, 1_000 * (ix as i64 + 1), event)
        })
        .collect::<Vec<_>>();
    read::blocks_and_starts(events)
}

fn page(read: (Vec<Block>, Vec<i64>), cx: &mut TestAppContext) -> &mut VisualTestContext {
    show(read, cx).1
}

fn show((blocks, starts): (Vec<Block>, Vec<i64>), cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    // A body takes its whole height at once, so a click lands where the row was drawn.
    cx.update(|cx| cx.set_reduce_motion(true));
    let (page, cx) = cx.add_window_view(|_, _| Page {
        blocks,
        starts,
        state: RowState::default(),
        list: TranscriptList::default(),
    });
    draw(cx);
    (page, cx)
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
    let read = events(log);
    let step = read
        .0
        .iter()
        .position(|block| matches!(block.inner(), Block::Tool { .. }))
        .expect("the sub-agent's step");
    let selector: &'static str = Box::leak(format!("tool-row-{step}").into_boxed_str());
    let cx = page(read, cx);
    assert!(
        cx.debug_bounds(selector).is_none(),
        "a closed sub-agent hides its steps"
    );
    click("agent-a1", cx);
    assert!(cx.debug_bounds(selector).is_some(), "an open one shows them");
    click("agent-a1", cx);
    assert!(cx.debug_bounds(selector).is_none());
}

/// A step of a sub-agent that ran beside the lead's work lands above it, so every row under it moves down one.
#[gpui_kit::test]
fn what_is_open_stays_open_when_a_step_lands_above_it(cx: &mut TestAppContext) {
    let thought = |text: &str| json!({ "kind": "thinking", "id": text, "text": text });
    let mut log = vec![
        json!({
            "kind": "tool", "id": "a1", "name": "Task", "summary": "Read the routes",
            "input": { "description": "Read the routes", "prompt": "List every route" },
        }),
        json!({ "kind": "text", "id": "t1", "text": "Meanwhile, the tests." }),
        thought("The tests need a server."),
        json!({ "kind": "text", "id": "t2", "text": "They need a server." }),
        thought("It starts slowly."),
    ];
    let (page, cx) = show(events(log.clone()), cx);
    let opened = |page: &Page| {
        let thoughts = page.blocks.iter().enumerate();
        thoughts
            .filter(|(ix, block)| {
                matches!(block.inner(), Block::Thinking(..))
                    && page.state.open.contains(&super::rows::thought_key(page.key(*ix)))
            })
            .map(|(_, block)| match block.inner() {
                Block::Thinking(text, _) => text.clone(),
                _ => unreachable!("only thoughts are here"),
            })
            .collect::<Vec<_>>()
    };
    page.update(cx, |page, cx| {
        let first = page
            .blocks
            .iter()
            .position(|block| matches!(block.inner(), Block::Thinking(..)))
            .expect("the first thought");
        let key = super::rows::thought_key(page.key(first));
        super::rows::toggle(page, &key, cx);
    });
    page.read_with(cx, |page, _| assert_eq!(opened(page), ["The tests need a server."]));
    log.extend(shell("c1", Some("a1")));
    let (blocks, starts) = events(log);
    page.update(cx, |page, cx| {
        (page.blocks, page.starts) = (blocks, starts);
        cx.notify();
    });
    draw(cx);
    page.read_with(cx, |page, _| assert_eq!(opened(page), ["The tests need a server."]));
}
