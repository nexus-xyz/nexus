//! Diffing a Code session's block list across refreshes without disturbing unchanged rows.
//!
//! Background subagents insert [`Block::Inside`] items into the middle of `blocks`, shifting the flat index of every
//! later block even while the subagent row is collapsed. Matching blocks by their originating event (`starts`) lets
//! `CodeView::set` splice at each actual insertion point, keep cached `TextViewState` entities alive, and avoid
//! remeasuring unrelated user or work-fold rows.

use std::collections::HashMap;
use std::ops::Range;

use crate::code::Block;
use crate::workspace::answer_links;

/// Stable identity of one block across mid-list insertions and older-page prepends.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum BlockKey {
    /// A block originating from event `seq`, discriminated by kind when one event emits two blocks
    /// (for example, `TurnEnd` with an error emits both `Turn` and `Error` at the same `seq`).
    Event { seq: i64, kind: BlockKind },
    /// A page card linked or written in a turn (multiple linked pages can share one text block's `seq`).
    Page { start: i64, page_id: String },
    /// A setup script row, stable by its setup id.
    Setup(String),
    /// An approval prompt, stable by its request id.
    Approval(String),
    /// Synthetic end marker for subagent `call_id` (`starts` entry is `i64::MAX`).
    AgentEnd(String),
    /// Synthetic trailing plan summary (`starts` entry is `i64::MAX`).
    Plan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BlockKind {
    User,
    Turn,
    Text,
    Thinking,
    Tool,
    Agent,
    Error,
    Omitted,
    Notice,
    Queued,
}

/// One operation to apply to `GPUI`'s `ListState`, in order, to move from `old` to `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ListEdit {
    Remeasure(Range<usize>),
    Splice { range: Range<usize>, count: usize },
}

/// How `retain_texts` handles one slot of the new `blocks` slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextMatch {
    /// Reuse `cached[old_ix]` untouched: same event and identical Markdown.
    Keep(usize),
    /// Reuse `cached[old_ix]` and call `set_text`: same event, Markdown changed.
    Update(usize),
    /// No reusable entity: create lazily when the virtual list renders this row.
    Fresh,
}

pub(super) fn block_key(block: &Block, seq: i64) -> BlockKey {
    match block.inner() {
        Block::Setup(row) => BlockKey::Setup(row.id.clone()),
        Block::User { .. } => BlockKey::Event {
            seq,
            kind: BlockKind::User,
        },
        Block::Turn { .. } => BlockKey::Event {
            seq,
            kind: BlockKind::Turn,
        },
        Block::Text(_) => BlockKey::Event {
            seq,
            kind: BlockKind::Text,
        },
        Block::Thinking(..) => BlockKey::Event {
            seq,
            kind: BlockKind::Thinking,
        },
        Block::Tool { .. } => BlockKey::Event {
            seq,
            kind: BlockKind::Tool,
        },
        Block::Agent(_) => BlockKey::Event {
            seq,
            kind: BlockKind::Agent,
        },
        Block::AgentEnd(end) => BlockKey::AgentEnd(end.call_id.clone()),
        Block::Page { page_id, .. } => BlockKey::Page {
            start: seq,
            page_id: page_id.clone(),
        },
        Block::Approval { request_id, .. } => BlockKey::Approval(request_id.clone()),
        Block::Error(..) => BlockKey::Event {
            seq,
            kind: BlockKind::Error,
        },
        Block::Omitted => BlockKey::Event {
            seq,
            kind: BlockKind::Omitted,
        },
        Block::Notice(_) => BlockKey::Event {
            seq,
            kind: BlockKind::Notice,
        },
        Block::Queued { .. } => BlockKey::Event {
            seq,
            kind: BlockKind::Queued,
        },
        Block::Plan(_) => BlockKey::Plan,
        Block::Inside { .. } => unreachable!("Block::inner unwraps Block::Inside"),
    }
}

/// Plan minimal `ListState` edits from `old_blocks` to `new_blocks`, aligning unchanged and in-place-updated
/// blocks by [`BlockKey`] so each insertion splices at its own position instead of spanning across unrelated rows.
pub(super) fn plan_list_edits(
    old_blocks: &[Block],
    old_starts: &[i64],
    new_blocks: &[Block],
    new_starts: &[i64],
) -> Vec<ListEdit> {
    let old_keys: Vec<BlockKey> = old_blocks
        .iter()
        .enumerate()
        .map(|(ix, block)| block_key(block, old_starts.get(ix).copied().unwrap_or(i64::MAX)))
        .collect();
    let new_keys: Vec<BlockKey> = new_blocks
        .iter()
        .enumerate()
        .map(|(ix, block)| block_key(block, new_starts.get(ix).copied().unwrap_or(i64::MAX)))
        .collect();

    let anchors = unique_lis_anchors(&old_keys, &new_keys);

    let mut edits = Vec::new();
    let mut old_cursor = 0usize;
    let mut new_cursor = 0usize;
    let mut list_cursor = 0usize;

    for (old_ix, new_ix) in anchors {
        emit_gap(&mut edits, &mut list_cursor, old_ix - old_cursor, new_ix - new_cursor);
        if old_blocks[old_ix] != new_blocks[new_ix] {
            push_remeasure(&mut edits, list_cursor..list_cursor + 1);
        }
        old_cursor = old_ix + 1;
        new_cursor = new_ix + 1;
        list_cursor += 1;
    }

    emit_gap(
        &mut edits,
        &mut list_cursor,
        old_blocks.len() - old_cursor,
        new_blocks.len() - new_cursor,
    );
    edits
}

/// Match each new `Block::Text` to a previously cached `TextViewState` by its originating event `seq`.
pub(super) fn plan_text_retention(
    old_blocks: &[Block],
    old_starts: &[i64],
    has_cached: impl Fn(usize) -> bool,
    new_blocks: &[Block],
    new_starts: &[i64],
) -> Vec<TextMatch> {
    // Only cached visible rows enter the lookup map, so this stays proportional to visible text blocks.
    let mut cached_by_seq: HashMap<i64, Option<usize>> = HashMap::new();
    for (ix, block) in old_blocks.iter().enumerate() {
        if !has_cached(ix) || !matches!(block.inner(), Block::Text(_)) {
            continue;
        }
        let seq = old_starts.get(ix).copied().unwrap_or(i64::MAX);
        if seq == i64::MAX {
            continue;
        }
        cached_by_seq
            .entry(seq)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(ix));
    }

    let mut plan = Vec::with_capacity(new_blocks.len());
    for (ix, block) in new_blocks.iter().enumerate() {
        let Block::Text(markdown) = block.inner() else {
            plan.push(TextMatch::Fresh);
            continue;
        };
        let seq = new_starts.get(ix).copied().unwrap_or(i64::MAX);
        let matched = cached_by_seq
            .get_mut(&seq)
            .and_then(Option::take)
            .map(|old_ix| match old_blocks[old_ix].inner() {
                Block::Text(old) if old == markdown => TextMatch::Keep(old_ix),
                _ => TextMatch::Update(old_ix),
            })
            .unwrap_or(TextMatch::Fresh);
        plan.push(matched);
    }
    plan
}

/// Indices in `new_blocks` of pre-existing `Block::User` rows whose [`answer_links::Answer`] changed.
pub(super) fn changed_answer_rows(old_blocks: &[Block], new_blocks: &[Block]) -> Vec<usize> {
    let old_answers: HashMap<i64, answer_links::Answer> = old_blocks
        .iter()
        .enumerate()
        .filter_map(|(ix, block)| match block {
            Block::User { seq, .. } => Some((*seq, answer_links::answer_of(old_blocks, ix))),
            _ => None,
        })
        .collect();

    new_blocks
        .iter()
        .enumerate()
        .filter_map(|(ix, block)| match block {
            Block::User { seq, .. } => {
                let old = old_answers.get(seq)?;
                (answer_links::answer_of(new_blocks, ix) != *old).then_some(ix)
            }
            _ => None,
        })
        .collect()
}

/// Emit edits for an unmatched gap of `old_len` items replaced by `new_len` items at `list_cursor`.
/// Overlapping items are remeasured in place so an anchor on a boundary item (such as an older-page join
/// whose `seq` changed) keeps its pixel offset; only the net insertions or removals splice.
fn emit_gap(edits: &mut Vec<ListEdit>, list_cursor: &mut usize, old_len: usize, new_len: usize) {
    let in_place = old_len.min(new_len);
    if in_place > 0 {
        push_remeasure(edits, *list_cursor..*list_cursor + in_place);
    }
    let rem_old = old_len - in_place;
    let rem_new = new_len - in_place;
    if rem_old > 0 || rem_new > 0 {
        edits.push(ListEdit::Splice {
            range: *list_cursor + in_place..*list_cursor + old_len,
            count: rem_new,
        });
    }
    *list_cursor += new_len;
}

fn push_remeasure(edits: &mut Vec<ListEdit>, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    if let Some(ListEdit::Remeasure(last)) = edits.last_mut()
        && last.end == range.start
    {
        last.end = range.end;
        return;
    }
    edits.push(ListEdit::Remeasure(range));
}

/// Longest order-preserving match of keys that appear once in `old_keys` and once in `new_keys`.
fn unique_lis_anchors(old_keys: &[BlockKey], new_keys: &[BlockKey]) -> Vec<(usize, usize)> {
    let mut old_counts: HashMap<&BlockKey, usize> = HashMap::with_capacity(old_keys.len());
    for key in old_keys {
        *old_counts.entry(key).or_insert(0) += 1;
    }
    let mut new_pos: HashMap<&BlockKey, Option<usize>> = HashMap::with_capacity(new_keys.len());
    for (ix, key) in new_keys.iter().enumerate() {
        new_pos.entry(key).and_modify(|slot| *slot = None).or_insert(Some(ix));
    }

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (old_ix, key) in old_keys.iter().enumerate() {
        if old_counts.get(key) != Some(&1) {
            continue;
        }
        if let Some(&Some(new_ix)) = new_pos.get(key) {
            pairs.push((old_ix, new_ix));
        }
    }
    if pairs.is_empty() {
        return Vec::new();
    }

    // Standard patience-sort LIS on `new_ix`: O(n) when monotonic (the common case), O(n log n) with moves.
    let mut tails: Vec<usize> = Vec::with_capacity(pairs.len());
    let mut prev: Vec<Option<usize>> = vec![None; pairs.len()];
    for (idx, &(_, new_ix)) in pairs.iter().enumerate() {
        let pos = tails.partition_point(|&tail_idx| pairs[tail_idx].1 < new_ix);
        if pos > 0 {
            prev[idx] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(idx);
        } else {
            tails[pos] = idx;
        }
    }

    let mut out = Vec::with_capacity(tails.len());
    let mut cur = tails.last().copied();
    while let Some(idx) = cur {
        out.push(pairs[idx]);
        cur = prev[idx];
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::{AgentEnd, AgentRow};
    use nexus_workbench::event::TurnStatus;
    use serde_json::json;

    #[derive(Debug, Clone, PartialEq)]
    struct SimItem {
        key: Option<BlockKey>,
        measured: bool,
    }

    /// Minimal `ListState` model matching `vendor/gpui-pre/src/elements/list.rs`'s `remeasure_items` and `splice`.
    fn apply_edits(
        old_blocks: &[Block],
        old_starts: &[i64],
        edits: &[ListEdit],
        anchor: &mut (usize, f32),
    ) -> Vec<SimItem> {
        let mut items: Vec<SimItem> = old_blocks
            .iter()
            .enumerate()
            .map(|(ix, block)| SimItem {
                key: Some(block_key(block, old_starts[ix])),
                measured: true,
            })
            .collect();
        for edit in edits {
            match edit {
                ListEdit::Remeasure(range) => {
                    for item in &mut items[range.clone()] {
                        item.measured = false;
                    }
                }
                ListEdit::Splice { range, count } => {
                    items.splice(
                        range.clone(),
                        std::iter::repeat_n(
                            SimItem {
                                key: None,
                                measured: false,
                            },
                            *count,
                        ),
                    );
                    if range.contains(&anchor.0) {
                        *anchor = (range.start, 0.);
                    } else if range.end <= anchor.0 {
                        anchor.0 = anchor.0 - range.len() + count;
                    }
                }
            }
        }
        items
    }

    fn user(seq: i64) -> Block {
        Block::User {
            seq,
            at: 0,
            text: format!("user {seq}"),
            from: None,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        }
    }

    fn agent(call_id: &str, activity: Option<&str>, steps: u64) -> Block {
        let mut row = AgentRow::of(call_id, &json!({"description": call_id}), None);
        row.activity = activity.map(str::to_string);
        row.steps = steps;
        Block::Agent(Box::new(row))
    }

    fn agent_end(call_id: &str, running: bool, empty: bool) -> Block {
        Block::Inside {
            path: vec![call_id.into()],
            block: Box::new(Block::AgentEnd(Box::new(AgentEnd {
                call_id: call_id.into(),
                running,
                empty,
                outcome: None,
            }))),
        }
    }

    fn inside_tool(call_id: &str, tool_id: &str) -> Block {
        Block::Inside {
            path: vec![call_id.into()],
            block: Box::new(Block::Tool {
                call_id: tool_id.into(),
                name: "Read".into(),
                summary: format!("src/{tool_id}.rs"),
                error: None,
                edit: None,
                images: Vec::new(),
                call: Default::default(),
            }),
        }
    }

    #[test]
    fn two_subagents_updating_in_one_read_splice_separately_and_keep_middle_anchor() {
        let old_blocks = vec![
            user(1),
            agent("a1", Some("Read x.rs"), 1),
            inside_tool("a1", "t1"),
            agent_end("a1", true, false),
            Block::Text("middle answer".into()),
            agent("a2", Some("Search y"), 1),
            inside_tool("a2", "t2"),
            agent_end("a2", true, false),
            Block::Text("tail answer".into()),
        ];
        let old_starts = vec![1, 2, 3, i64::MAX, 4, 5, 6, i64::MAX, 7];

        // Both a1 and a2 insert a new step in the same coalesced read.
        let new_blocks = vec![
            user(1),
            agent("a1", Some("Read z.rs"), 2),
            inside_tool("a1", "t1"),
            inside_tool("a1", "t3"),
            agent_end("a1", true, false),
            Block::Text("middle answer".into()),
            agent("a2", Some("Search w"), 2),
            inside_tool("a2", "t2"),
            inside_tool("a2", "t4"),
            agent_end("a2", true, false),
            Block::Text("tail answer".into()),
        ];
        let new_starts = vec![1, 2, 3, 8, i64::MAX, 4, 5, 6, 9, i64::MAX, 7];

        let edits = plan_list_edits(&old_blocks, &old_starts, &new_blocks, &new_starts);
        assert_eq!(
            edits,
            vec![
                ListEdit::Remeasure(1..2),
                ListEdit::Splice { range: 3..3, count: 1 },
                ListEdit::Remeasure(6..7),
                ListEdit::Splice { range: 8..8, count: 1 },
            ]
        );

        // Anchor on "middle answer" (old ix 4, offset 42.0) moves to new ix 5 with offset intact.
        let mut middle_anchor = (4, 42.);
        let sim = apply_edits(&old_blocks, &old_starts, &edits, &mut middle_anchor);
        assert_eq!(sim.len(), new_blocks.len());
        assert_eq!(middle_anchor, (5, 42.));
        assert!(sim[5].measured, "middle answer keeps its cached height");
        assert!(sim[10].measured, "tail answer keeps its cached height");

        // Anchor on "tail answer" (old ix 8, offset 17.0) moves to new ix 10 with offset intact.
        let mut tail_anchor = (8, 17.);
        apply_edits(&old_blocks, &old_starts, &edits, &mut tail_anchor);
        assert_eq!(tail_anchor, (10, 17.));
    }

    #[test]
    fn subagent_finishing_remeasures_in_place_without_splicing() {
        let old_blocks = vec![
            user(1),
            agent("a1", Some("Read a.rs"), 2),
            inside_tool("a1", "t1"),
            agent_end("a1", true, false),
            Block::Text("after".into()),
        ];
        let old_starts = vec![1, 2, 3, i64::MAX, 4];

        let mut done_row = AgentRow::of("a1", &json!({"description": "a1"}), None);
        done_row.status = nexus_workbench::crew_fold::AgentStatus::Done;
        done_row.steps = 2;
        let new_blocks = vec![
            user(1),
            Block::Agent(Box::new(done_row)),
            inside_tool("a1", "t1"),
            agent_end("a1", false, false),
            Block::Text("after".into()),
        ];

        let edits = plan_list_edits(&old_blocks, &old_starts, &new_blocks, &old_starts);
        assert_eq!(edits, vec![ListEdit::Remeasure(1..2), ListEdit::Remeasure(3..4)]);
    }

    #[test]
    fn text_retention_keeps_entities_across_mid_list_insertions() {
        let old_blocks = vec![
            agent("a1", None, 0),
            agent_end("a1", true, true),
            Block::Text("first".into()),
            Block::Text("second".into()),
        ];
        let old_starts = vec![1, i64::MAX, 2, 3];

        let new_blocks = vec![
            agent("a1", Some("Read x"), 1),
            inside_tool("a1", "t1"),
            agent_end("a1", true, false),
            Block::Text("first".into()),
            Block::Text("second\n\nmore".into()),
        ];
        let new_starts = vec![1, 4, i64::MAX, 2, 3];

        let plan = plan_text_retention(
            &old_blocks,
            &old_starts,
            |ix| matches!(ix, 2 | 3),
            &new_blocks,
            &new_starts,
        );
        assert_eq!(
            plan,
            vec![
                TextMatch::Fresh,
                TextMatch::Fresh,
                TextMatch::Fresh,
                TextMatch::Keep(2),
                TextMatch::Update(3),
            ]
        );
    }

    #[test]
    fn subagent_steps_do_not_invalidate_user_answer_links() {
        let old_blocks = vec![
            user(1),
            agent("a1", None, 0),
            agent_end("a1", true, true),
            Block::Text("Working on it.".into()),
        ];
        let new_blocks = vec![
            user(1),
            agent("a1", Some("Read foo.rs"), 1),
            inside_tool("a1", "t1"),
            agent_end("a1", true, false),
            Block::Text("Working on it.".into()),
        ];
        assert!(changed_answer_rows(&old_blocks, &new_blocks).is_empty());

        let mut with_turn = new_blocks.clone();
        with_turn.push(Block::Turn {
            seq: 9,
            at: 0,
            status: TurnStatus::Completed,
            duration_ms: 10,
            cost_usd: None,
            tokens: 0,
            model: None,
            reverted: false,
        });
        assert_eq!(changed_answer_rows(&new_blocks, &with_turn), vec![0]);
    }

    #[test]
    fn turn_and_error_sharing_a_seq_keep_distinct_keys() {
        let turn = Block::Turn {
            seq: 5,
            at: 0,
            status: TurnStatus::Error,
            duration_ms: 0,
            cost_usd: None,
            tokens: 0,
            model: None,
            reverted: false,
        };
        let err = Block::Error("failed".into(), None);
        assert_ne!(block_key(&turn, 5), block_key(&err, 5));
    }
}
