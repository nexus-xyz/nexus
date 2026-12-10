//! A Code session's runs of work, folded as the Nexus app's timeline folds them (`work-run.tsx`). The rule is
//! `nexus_workbench::work_folds`: the calls between two answers share a card headed by what they did ("Explored 6
//! files, ran 2 commands"). Cards start closed until the person opens them, including while work runs.
//! Beside a step that matters (an edit, a sub-agent, a plan), four or more routine steps fold into
//! one row. A card past 40 parts offers "Show N earlier steps". A thought reads "Thought for 14 s" and opens to its
//! text.
//!
//! The transcript is a list with one item per block, so a card's header and a fold's row draw on their first block's
//! item, and a closed card's other blocks draw nothing.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::work_folds::{self, Card, Segment, Step};

use super::code_view::{CodeView, hidden_tool};
use super::{View, Workspace, disclosure};
use crate::code::Block;
use crate::palette::Palette;

/// Cards and nested folds can start on the same block, but keep separate disclosure states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Card(i64),
    Fold(i64),
}

impl Key {
    pub(super) fn anchor(self) -> i64 {
        match self {
            Self::Card(anchor) | Self::Fold(anchor) => anchor,
        }
    }
}

/// A card's header or a fold's row, drawn on its first block.
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    /// Its open state's key: its first block's originating event seq.
    pub key: Key,
    pub label: String,
    /// "6 steps · 1 failed" on a fold; "1 failed" on a card.
    pub facts: Option<String>,
    pub open: bool,
}

/// How block `ix` draws inside its run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Place {
    pub header: Option<Head>,
    /// "Show N earlier steps": the card's key and the steps it hides.
    pub earlier: Option<(i64, usize)>,
    pub fold: Option<Head>,
    /// The block's own row is hidden: its card or its fold is closed, or it is among the earlier steps.
    pub hidden: bool,
    /// The row sits in an open card (one step in), or in an open fold inside it (two).
    pub depth: u8,
}

/// Blocks a run is made of: tool calls and thinking. A `start_session` call that started a subsession is its card
/// (`subsession_card.rs`), which never folds away, as an edit or anything that waits on the person never does.
pub(super) fn in_run(block: &Block) -> bool {
    match block {
        Block::Tool { call, .. } => call.output.as_ref().is_none_or(|output| output.subsession.is_none()),
        Block::Thinking(..) => true,
        _ => false,
    }
}

fn step_of(block: &Block, running: bool) -> Step {
    match block {
        Block::Tool {
            name, error, images, ..
        } => Step::Call {
            name: name.clone(),
            running,
            failed: error.is_some(),
            marked: !images.is_empty(),
        },
        _ => Step::Thinking,
    }
}

/// Originating event seq for block `ix`, or `None` for synthetic rows (`i64::MAX`) or out-of-range indices.
pub(super) fn event_seq(starts: &[i64], ix: usize) -> Option<i64> {
    starts.get(ix).copied().filter(|&seq| seq != i64::MAX)
}

/// Stable `i64` key for block `ix`: its event seq when present, else a negative index fallback that never
/// collides with real event seqs or `SideChat`'s `0..len` indices.
pub(super) fn stable_key(starts: &[i64], ix: usize) -> i64 {
    event_seq(starts, ix).unwrap_or_else(|| -(ix as i64) - 1)
}

/// Per-block fold keys: `Some(seq)` only for blocks that can participate in a work-fold run (`Tool` and
/// `Thinking`), `None` for every other block so shared-`seq` non-fold pairs (`Text`/`Page`, `Turn`/`Error`)
/// never overwrite each other in fold diff maps.
pub fn fold_keys(blocks: &[Block], starts: &[i64]) -> Vec<Option<i64>> {
    debug_assert_eq!(blocks.len(), starts.len());
    blocks
        .iter()
        .enumerate()
        .map(|(ix, block)| in_run(block).then(|| event_seq(starts, ix)).flatten())
        .collect()
}

/// Each block's place. `keys`: each block's stable key (its originating event seq, `CodeView::starts`); `open`: the
/// cards and folds the person opened or closed, by key; `all`: the cards whose earlier steps they asked to see.
pub fn layout(blocks: &[Block], keys: &[i64], open: &HashMap<Key, bool>, all: &HashSet<i64>) -> Vec<Place> {
    debug_assert_eq!(blocks.len(), keys.len());
    let mut places = vec![Place::default(); blocks.len()];
    let key = |ix: usize| stable_key(keys, ix);
    // The last block of the agent's work: a run that reaches it is the turn's work in progress.
    let tail = crate::code::work_tail(blocks);
    let mut ix = 0;
    while ix < blocks.len() {
        if !in_run(&blocks[ix]) {
            ix += 1;
            continue;
        }
        let mut members = Vec::new();
        let mut end = ix;
        while end < blocks.len() && in_run(&blocks[end]) {
            if !matches!(&blocks[end], Block::Tool { name, .. } if hidden_tool(name)) {
                members.push(end);
            }
            end += 1;
        }
        ix = end;
        let live = tail.is_some_and(|tail| tail < end);
        let last = members.last().copied();
        let steps: Vec<Step> = members
            .iter()
            .map(|&at| step_of(&blocks[at], live && Some(at) == last))
            .collect();
        for card in work_folds::cards(&steps, live) {
            let Card::Tools {
                steps: range, parts, ..
            } = card
            else {
                continue;
            };
            if range.len() < 2 {
                continue;
            }
            let run = &steps[range.clone()];
            let first = members[range.start];
            let card_key = key(first);
            let is_open = open.get(&Key::Card(card_key)).copied().unwrap_or(false);
            let failed = work_folds::fold_failures(run);
            places[first].header = Some(Head {
                key: Key::Card(card_key),
                label: work_folds::fold_summary(run),
                facts: (failed > 0).then(|| format!("{failed} failed")),
                open: is_open,
            });
            let rows: Vec<usize> = range.clone().map(|step| members[step]).collect();
            if !is_open {
                for at in rows {
                    places[at].hidden = true;
                }
                continue;
            }
            for &at in &rows {
                places[at].depth = 1;
            }
            let hidden = if all.contains(&card_key) {
                0
            } else {
                parts.len().saturating_sub(work_folds::RUN_TAIL)
            };
            if hidden > 0 {
                let mut count = 0;
                for part in &parts[..hidden] {
                    let steps_of: Range<usize> = match part {
                        Segment::Step(at) => *at..*at + 1,
                        Segment::Fold(fold) => fold.clone(),
                    };
                    count += steps_of.len();
                    for step in steps_of {
                        places[members[step]].hidden = true;
                    }
                }
                places[first].earlier = Some((card_key, count));
            }
            for part in &parts[hidden..] {
                let Segment::Fold(fold) = part else {
                    continue;
                };
                let fold_first = members[fold.start];
                let fold_key = key(fold_first);
                let fold_open = open.get(&Key::Fold(fold_key)).copied().unwrap_or(false);
                places[fold_first].fold = Some(Head {
                    key: Key::Fold(fold_key),
                    label: work_folds::fold_summary(&steps[fold.clone()]),
                    facts: Some(work_folds::fold_facts(&steps[fold.clone()])),
                    open: fold_open,
                });
                for step in fold.clone() {
                    let place = &mut places[members[step]];
                    place.hidden = !fold_open;
                    place.depth = 2;
                }
            }
        }
    }
    places
}

/// Indices in `new` whose block's [`Place`] changed relative to `old`, matching each fold-eligible block by its
/// stable key (`fold_keys`). Mid-list insertions shift indices without marking unchanged cards for remeasurement.
pub(super) fn changed_indices(
    old_keys: &[Option<i64>],
    old: &[Place],
    new_keys: &[Option<i64>],
    new: &[Place],
) -> Vec<usize> {
    let previous: HashMap<i64, &Place> = old_keys
        .iter()
        .zip(old)
        .filter_map(|(&key, place)| key.map(|key| (key, place)))
        .collect();
    let default = Place::default();
    new_keys
        .iter()
        .zip(new)
        .enumerate()
        .filter_map(|(ix, (&key, place))| {
            let was = key.and_then(|key| previous.get(&key).copied()).unwrap_or(&default);
            (was != place).then_some(ix)
        })
        .collect()
}

impl CodeView {
    /// Lay the runs out again, and have the list measure the blocks whose place changed.
    pub fn relayout(&mut self) {
        let old_keys = fold_keys(&self.blocks, &self.starts);
        self.relayout_from(&old_keys);
    }

    /// Lay the runs out again after `self.blocks` and `self.starts` changed from `old_keys`.
    pub fn relayout_from(&mut self, old_keys: &[Option<i64>]) {
        let places = layout(&self.blocks, &self.starts, &self.fold_open, &self.fold_all);
        let new_keys = fold_keys(&self.blocks, &self.starts);
        self.fold_moving.note(old_keys, &self.folds, &new_keys, &places);
        for ix in changed_indices(old_keys, &self.folds, &new_keys, &places) {
            self.list.remeasure_items(ix..ix + 1);
        }
        self.folds = places;
    }

    /// Block `key`'s rail depth while its card or fold eases it in or out; `None` at rest.
    pub fn fold_motion(&self, key: i64) -> Option<u8> {
        self.fold_moving.depth(key)
    }
}

/// The rows a card or fold just showed or hid, by key: when, and the rail depth they draw at while they ease
/// (`motion::reveal`). A row closed at rest builds nothing; one that just closed draws until it has folded away.
#[derive(Default)]
pub struct Moving(HashMap<i64, (Instant, u8)>);

impl Moving {
    /// Note the blocks whose hidden state changed from `old` to `new`, matched by stable fold key, at the deeper of
    /// their two rail depths. Unseen keys start at rest rather than animating in.
    pub fn note(&mut self, old_keys: &[Option<i64>], old: &[Place], new_keys: &[Option<i64>], new: &[Place]) {
        let now = Instant::now();
        self.0.retain(|_, (at, _)| now.duration_since(*at) < MOVING);
        let previous: HashMap<i64, &Place> = old_keys
            .iter()
            .zip(old)
            .filter_map(|(&key, place)| key.map(|key| (key, place)))
            .collect();
        for (&key, place) in new_keys.iter().zip(new) {
            let Some(key) = key else {
                continue;
            };
            if let Some(was) = previous.get(&key)
                && was.hidden != place.hidden
            {
                self.0.insert(key, (now, was.depth.max(place.depth)));
            }
        }
    }

    /// Block `key`'s rail depth while it eases in or out; `None` at rest.
    pub fn depth(&self, key: i64) -> Option<u8> {
        self.0
            .get(&key)
            .filter(|(at, _)| at.elapsed() < MOVING)
            .map(|(_, depth)| *depth)
    }
}

/// How long a row that a card or fold hid keeps drawing: the fold's own time and a margin, so it never cuts short.
const MOVING: Duration = Duration::from_millis(crate::motion::COLLAPSE.as_millis() as u64 * 2);

impl Workspace {
    /// Open or close the card or fold `key`, now `open` or closed.
    fn toggle_fold(&mut self, key: Key, open: bool, cx: &mut Context<Self>) {
        if let View::Code(view) = &mut self.view {
            view.fold_open.insert(key, !open);
            view.relayout();
            cx.notify();
        }
    }

    fn show_earlier(&mut self, key: i64, cx: &mut Context<Self>) {
        if let View::Code(view) = &mut self.view {
            view.fold_all.insert(key);
            view.relayout();
            cx.notify();
        }
    }

    fn toggle_thought(&mut self, ix: usize, key: i64, cx: &mut Context<Self>) {
        if let View::Code(view) = &mut self.view {
            if !view.thoughts_open.remove(&key) {
                view.thoughts_open.insert(key);
            }
            view.list.remeasure_items(ix..ix + 1);
            cx.notify();
        }
    }

    /// What block `ix` draws above its own row: its card's header, "Show N earlier steps", its fold's row.
    pub(super) fn fold_lead(&self, place: &Place, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut lead = Vec::new();
        if let Some(head) = &place.header {
            lead.push(self.head_row("card", head, 0, palette, cx));
        }
        if let Some((key, steps)) = place.earlier {
            lead.push(
                earlier_row("earlier", key, steps, palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_earlier(key, cx)))
                    .into_any_element(),
            );
        }
        if let Some(head) = &place.fold {
            lead.push(self.head_row("fold", head, 1, palette, cx));
        }
        lead
    }

    /// A card's header or a fold's row: a chevron, what its steps did, its facts. A click opens or closes it.
    fn head_row(
        &self,
        kind: &'static str,
        head: &Head,
        depth: u8,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (key, open) = (head.key, head.open);
        head_row(kind, head, depth, palette)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(key, open, cx)))
            .into_any_element()
    }

    /// A thought (`ThinkingRow`): "Thought for 14 s", opening to its text.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn thought_row(
        &self,
        ix: usize,
        key: i64,
        text: &str,
        ms: Option<u64>,
        open: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Find's marks, as a message's are.
        let marks = match &self.view {
            View::Code(view) if open => view.find_marks_in(ix, super::code_find::Part::Thinking, text),
            _ => Vec::new(),
        };
        let body = if marks.is_empty() {
            thought_body(text, palette)
        } else {
            thought_box(palette).child(StyledText::new(text.to_string()).with_highlights(marks))
        };
        gpui_kit::component::v_flex()
            .w_full()
            .child(
                thought_head("thought", key as u64, ms, open, palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_thought(ix, key, cx))),
            )
            // The text unfolds and folds over `COLLAPSE`, as the chevron turns (`motion/reveal.rs`).
            .child(crate::motion::reveal(
                ("thought-body", key as u64),
                open,
                Some(body.into_any_element()),
            ))
            .into_any_element()
    }
}

/// A card's header or a fold's row: a static chevron (never a loader: only the now line spins) and one plain
/// sentence, which goes to the strongest ink under the pointer; then its facts. Its owner opens it.
pub(super) fn head_row(kind: &'static str, head: &Head, depth: u8, palette: Palette) -> Stateful<Div> {
    let anchor = head.key.anchor();
    let group: SharedString = format!("{kind}-head-{anchor}").into();
    h_flex()
        .id((kind, anchor as u64))
        .group(group.clone())
        .w_full()
        .min_h(px(28.))
        .pl(px(INDENT * depth as f32))
        .gap(px(8.))
        .text_size(px(14.))
        .cursor_pointer()
        .child(disclosure("chevron", head.open, palette.faint))
        .child(
            div()
                .flex_none()
                .text_color(palette.muted)
                .group_hover(group, |style| style.text_color(palette.foreground))
                .child(head.label.clone()),
        )
        .when_some(head.facts.clone(), |row, facts| {
            row.child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(palette.faint)
                    .child(facts),
            )
        })
}

/// "Show N earlier steps", in an open card.
pub(super) fn earlier_row(kind: &'static str, key: i64, steps: usize, palette: Palette) -> Stateful<Div> {
    div()
        .id((kind, key as u64))
        .pl(px(INDENT))
        .py(px(4.))
        .text_size(px(13.))
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(|style| style.text_color(palette.foreground))
        .child(work_folds::earlier_label(steps))
}

/// A thought's row (`ThinkingRow`): its chevron and "Thought for 14 s". Its owner opens it.
pub(super) fn thought_head(
    kind: &'static str,
    key: u64,
    ms: Option<u64>,
    open: bool,
    palette: Palette,
) -> Stateful<Div> {
    let group: SharedString = format!("{kind}-{key}").into();
    h_flex()
        .id((kind, key))
        .group(group.clone())
        .w_full()
        .min_h(px(28.))
        .gap(px(8.))
        .text_size(px(14.))
        .cursor_pointer()
        .child(disclosure("chevron", open, palette.faint))
        .child(
            div()
                .text_color(palette.muted)
                .group_hover(group, |style| style.text_color(palette.foreground))
                .child(work_folds::thinking_label(ms)),
        )
}

/// An open thought's text, on the rail under its row.
pub(super) fn thought_body(text: &str, palette: Palette) -> Div {
    thought_box(palette).child(text.to_string())
}

fn thought_box(palette: Palette) -> Div {
    div()
        .ml(px(7.))
        .pl(px(14.))
        .py(px(4.))
        .border_l_1()
        .border_color(palette.border)
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(palette.faint)
}

/// How far a row in an open card, or a fold in it, sits in.
pub(super) const INDENT: f32 = 22.;

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::{Key, Place, layout};
    use crate::code::Block;

    fn tool(name: &str) -> Block {
        Block::Tool {
            call_id: String::new(),
            name: name.into(),
            summary: String::new(),
            error: None,
            edit: None,
            images: Vec::new(),
            call: Default::default(),
        }
    }

    fn turn() -> Block {
        Block::Turn {
            seq: 0,
            at: 0,
            status: nexus_workbench::event::TurnStatus::Completed,
            duration_ms: 0,
            cost_usd: None,
            tokens: 0,
            model: None,
            agent: None,
            reverted: false,
        }
    }

    fn no() -> (HashMap<Key, bool>, HashSet<i64>) {
        (HashMap::new(), HashSet::new())
    }

    fn seqs(len: usize) -> Vec<i64> {
        (0..len as i64).collect()
    }

    #[test]
    fn an_open_screenshot_card_keeps_routine_steps_folded() {
        let mut screenshot = tool("Read");
        let Block::Tool { images, .. } = &mut screenshot else {
            unreachable!()
        };
        images.push(crate::code_media::ToolImage {
            name: "screenshot.png".into(),
            media_type: "image/png",
            image: std::sync::Arc::new(gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, Vec::new())),
        });
        let blocks = [
            screenshot,
            tool("Read"),
            tool("Read"),
            tool("Read"),
            tool("Read"),
            Block::Text("Done".into()),
            turn(),
        ];
        let keys = seqs(blocks.len());
        let (mut open, all) = no();
        let places = layout(&blocks, &keys, &open, &all);
        assert!(!places[0].header.as_ref().expect("screenshot card").open);
        assert!(places[..5].iter().all(|place| place.hidden));
        open.insert(Key::Card(0), true);
        let places = layout(&blocks, &keys, &open, &all);
        assert!(places[0].header.as_ref().expect("screenshot card").open);
        assert!(
            !places[0].hidden,
            "a returned screenshot stays visible after the turn ends"
        );
        assert!(places[1..5].iter().all(|place| place.hidden));
        assert!(
            places[1].fold.is_some(),
            "routine work still folds beside the screenshot"
        );
    }

    #[test]
    fn a_finished_run_of_routine_steps_closes_to_its_header() {
        let blocks = [
            tool("Read"),
            tool("Bash"),
            tool("Grep"),
            Block::Text("Done".into()),
            turn(),
        ];
        let keys = seqs(blocks.len());
        let (open, all) = no();
        let places = layout(&blocks, &keys, &open, &all);
        let head = places[0].header.as_ref().expect("a header");
        assert_eq!(head.label, "Explored a file, ran a command");
        assert!(!head.open);
        assert!(places[..3].iter().all(|place| place.hidden));
        assert!(!places[3].hidden);
    }

    #[test]
    fn the_run_still_working_starts_closed_and_preserves_the_persons_choice() {
        let mut blocks = vec![tool("Read"), tool("Bash")];
        let (mut open, all) = no();
        let places = layout(&blocks, &seqs(blocks.len()), &open, &all);
        assert!(!places[0].header.as_ref().expect("a header").open);
        assert!(places.iter().all(|place| place.hidden));

        open.insert(Key::Card(0), true);
        blocks.push(tool("Bash"));
        let places = layout(&blocks, &seqs(blocks.len()), &open, &all);
        assert!(places[0].header.as_ref().expect("a header").open);
        assert!(places.iter().all(|place| !place.hidden && place.depth == 1));

        open.insert(Key::Card(0), false);
        blocks.push(tool("Bash"));
        assert!(
            layout(&blocks, &seqs(blocks.len()), &open, &all)
                .iter()
                .all(|place| place.hidden)
        );
        blocks.push(turn());
        assert!(
            layout(&blocks, &seqs(blocks.len()), &open, &all)[..4]
                .iter()
                .all(|place| place.hidden)
        );
    }

    #[test]
    fn an_edit_starts_closed_and_four_reads_beside_it_fold_when_opened() {
        let blocks = [
            tool("Read"),
            tool("Read"),
            tool("Read"),
            tool("Read"),
            tool("Edit"),
            turn(),
        ];
        let keys = seqs(blocks.len());
        let (mut open, all) = no();
        let places = layout(&blocks, &keys, &open, &all);
        assert!(!places[0].header.as_ref().expect("a header").open);
        assert!(places[..5].iter().all(|place| place.hidden));
        open.insert(Key::Card(0), true);
        let places = layout(&blocks, &keys, &open, &all);
        assert!(places[0].header.as_ref().expect("a header").open);
        let fold = places[0].fold.as_ref().expect("a fold");
        assert_eq!(fold.label, "Explored 4 files");
        assert_eq!(fold.facts.as_deref(), Some("4 steps"));
        assert!(places[..4].iter().all(|place| place.hidden));
        assert!(!places[4].hidden);

        open.insert(Key::Fold(0), true);
        assert!(
            layout(&blocks, &keys, &open, &all)[..5]
                .iter()
                .all(|place| !place.hidden)
        );
        open.insert(Key::Card(0), false);
        assert!(
            layout(&blocks, &keys, &open, &all)[..5]
                .iter()
                .all(|place| place.hidden)
        );
        open.insert(Key::Card(0), true);
        assert!(
            layout(&blocks, &keys, &open, &all)[..5]
                .iter()
                .all(|place| !place.hidden)
        );
    }

    #[test]
    fn what_the_person_opened_stays_open_by_its_key() {
        let blocks = [tool("Read"), tool("Bash"), turn()];
        let keys = [10, 11, 12];
        let (mut open, all) = no();
        open.insert(Key::Card(10), true);
        assert!(
            layout(&blocks, &keys, &open, &all)
                .iter()
                .take(2)
                .all(|place| !place.hidden)
        );
        // An older page put two blocks above: the same card is now at 2, with the same event seq key.
        let older = [Block::Text("a".into()), turn(), tool("Read"), tool("Bash"), turn()];
        let older_keys = [1, 2, 10, 11, 12];
        assert!(!layout(&older, &older_keys, &open, &all)[2].hidden);
    }

    #[test]
    fn a_closing_card_keeps_its_rows_drawing_on_the_rail_while_they_fold() {
        let blocks = [tool("Read"), tool("Bash"), Block::Text("Done".into()), turn()];
        let keys = [10, 11, 12, 13];
        let (mut open, all) = no();
        open.insert(Key::Card(10), true);
        let opened = layout(&blocks, &keys, &open, &all);
        open.insert(Key::Card(10), false);
        let closed = layout(&blocks, &keys, &open, &all);
        let fold_keys = super::fold_keys(&blocks, &keys);
        let mut moving = super::Moving::default();
        moving.note(&fold_keys, &opened, &fold_keys, &closed);
        assert_eq!(moving.depth(10), Some(1), "a step folds away at its rail depth");
        assert_eq!(moving.depth(11), Some(1));
        assert_eq!(moving.depth(12), None, "the answer under the card never moved");
    }

    #[test]
    fn subagent_steps_inserted_above_a_card_trigger_no_fold_motion_or_remeasure() {
        let nested = |n: i64| Block::Inside {
            path: vec!["agent".into()],
            block: Box::new(tool(&format!("Read-{n}"))),
        };
        let before = [
            nested(1),
            tool("Read"),
            tool("Grep"),
            Block::Text("Answer".into()),
            turn(),
        ];
        let before_keys = [2, 10, 11, 12, 13];
        let after = [
            nested(1),
            nested(2),
            tool("Read"),
            tool("Grep"),
            Block::Text("Answer".into()),
            turn(),
        ];
        let after_keys = [2, 20, 10, 11, 12, 13];

        for is_open in [false, true] {
            let (mut open, all) = no();
            if is_open {
                open.insert(Key::Card(10), true);
            }
            let old = layout(&before, &before_keys, &open, &all);
            let new = layout(&after, &after_keys, &open, &all);
            let old_fold_keys = super::fold_keys(&before, &before_keys);
            let new_fold_keys = super::fold_keys(&after, &after_keys);
            assert_eq!(new[2].header.as_ref().unwrap().open, is_open);
            assert_eq!(new[2].hidden, !is_open);

            let mut moving = super::Moving::default();
            moving.note(&old_fold_keys, &old, &new_fold_keys, &new);
            for key in after_keys {
                assert_eq!(moving.depth(key), None, "key {key} must not animate on mid-list insert");
            }
            assert!(
                super::changed_indices(&old_fold_keys, &old, &new_fold_keys, &new).is_empty(),
                "no existing block changed its fold place"
            );
        }
    }

    #[test]
    fn non_fold_blocks_sharing_a_seq_cannot_overwrite_fold_diff_maps() {
        let page = Block::Page {
            page_id: "pag_1".into(),
            title: Some("Notes".into()),
            turn: 1,
            seq: 12,
            written: false,
        };
        let blocks = [tool("Read"), tool("Grep"), Block::Text("hi".into()), page, turn()];
        let starts = [10, 11, 12, 12, 13];
        let keys = super::fold_keys(&blocks, &starts);
        assert_eq!(keys, vec![Some(10), Some(11), None, None, None]);
    }

    #[test]
    fn a_lone_step_and_the_plumbing_draw_as_before() {
        let blocks = [
            tool("Bash"),
            Block::Text("x".into()),
            tool("ToolSearch"),
            tool("Read"),
            turn(),
        ];
        let keys = seqs(blocks.len());
        let (open, all) = no();
        assert!(
            layout(&blocks, &keys, &open, &all)
                .iter()
                .all(|place| *place == Place::default())
        );
    }

    #[test]
    fn a_long_card_offers_its_earlier_steps() {
        let mut blocks: Vec<Block> = (0..45).map(|_| tool("Edit")).collect();
        blocks.push(turn());
        let keys = seqs(blocks.len());
        let (mut open, mut all) = no();
        open.insert(Key::Card(0), true);
        let places = layout(&blocks, &keys, &open, &all);
        assert_eq!(places[0].earlier, Some((0, 5)));
        assert!(places[..5].iter().all(|place| place.hidden));
        all.insert(0);
        assert!(layout(&blocks, &keys, &open, &all).iter().all(|place| !place.hidden));
    }
    #[test]
    fn nested_agent_work_keeps_its_own_visibility_outside_routine_cards() {
        let nested = Block::Inside {
            path: vec!["agent".into()],
            block: Box::new(tool("Read")),
        };
        let blocks = [tool("Read"), tool("Bash"), nested, tool("Read"), tool("Bash"), turn()];
        let keys = seqs(blocks.len());
        let (open, all) = no();
        let places = layout(&blocks, &keys, &open, &all);
        assert!(places[0].header.is_some());
        assert!(places[0].hidden && places[1].hidden);
        assert_eq!(places[2], Place::default(), "agent rows use their own fold state");
        assert!(places[3].header.is_some(), "routine cards never cross an agent body");
        assert!(places[3].hidden && places[4].hidden);
    }

    #[test]
    fn a_message_sent_into_the_run_leaves_its_layout_as_it_was() {
        let message = Block::User {
            seq: 3,
            at: 0,
            text: "also check the tests".into(),
            from: None,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        };
        let working = [tool("Read"), tool("Bash")];
        let sent = [tool("Read"), tool("Bash"), message];
        let (open, all) = no();
        assert_eq!(
            layout(&sent, &seqs(sent.len()), &open, &all)[..2],
            layout(&working, &seqs(working.len()), &open, &all)[..2]
        );
    }
}
