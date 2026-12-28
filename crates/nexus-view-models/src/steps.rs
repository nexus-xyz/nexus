//! How a transcript's steps fold. The tool calls and thoughts between two answers share a card, whose header says what
//! they did ("Explored 6 files, ran 2 commands"). In a card, four or more routine steps beside a step that matters
//! fold into one row. A long card shows its last parts, and offers the earlier ones.
//!
//! [`entries`] gives a transcript's rows in that shape. Which cards are open is the view's own; they start closed. The
//! rules for one run are [`nexus_session_types::work_folds`].
//!
//! `packages/kit/src/protocol/steps.ts` is the same in TypeScript. Both play `fixtures/transcript/steps.json`, so
//! change the rules there and here together.

use nexus_session_types::event::QUESTION_TOOL;
use nexus_session_types::work_folds::{self, RUN_TAIL, Segment, Step};

/// One row of a transcript, as the folds read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row<'a> {
    Thought,
    Call {
        /// The tool's name, as the agent called it.
        tool: &'a str,
        failed: bool,
        /// It stays in view, because it waits for the person, they denied it, or its result holds images.
        marked: bool,
    },
    /// A message of the person or of another session. It ends a run of steps, but not the agent's work: a message sent
    /// while a call runs lands after that call.
    Message,
    /// Any other row: an answer, a turn's end, a note, or a call that has a card of its own.
    Other,
}

/// What a transcript shows, in order. A number is a row's place in the input. A call that shows nothing
/// ([`hidden_tool`]) is in none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Row(usize),
    Card(Card),
}

/// Two steps or more under one header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub rows: Vec<usize>,
    /// What the steps did: "Explored 6 files, ran 2 commands".
    pub label: String,
    /// How many of the steps failed. The header says "2 failed" when any did.
    pub failed: usize,
    pub parts: Vec<Part>,
    /// The first parts, which an open card leaves out until the person asks for them.
    pub earlier: Option<Earlier>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Step(usize),
    Fold(Fold),
}

impl Part {
    /// The rows it holds.
    pub fn rows(&self) -> &[usize] {
        match self {
            Self::Step(row) => std::slice::from_ref(row),
            Self::Fold(fold) => &fold.rows,
        }
    }
}

/// Routine steps in one row of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fold {
    pub rows: Vec<usize>,
    pub label: String,
    pub failed: usize,
}

impl Fold {
    /// "6 steps · 1 failed", beside its label.
    pub fn facts(&self) -> String {
        work_folds::facts(self.rows.len(), self.failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Earlier {
    /// How many of the card's first parts it leaves out.
    pub parts: usize,
    /// How many steps those hold, for "Show 12 earlier steps".
    pub steps: usize,
}

/// Tools whose calls take no row. `ToolSearch` loads another tool's definition, and that tool's own call shows. A
/// question shows as the question. Waiting on a subsession and messaging one show in the subsession's card.
pub fn hidden_tool(name: &str) -> bool {
    matches!(name, "ToolSearch" | QUESTION_TOOL) || said_by_card(name)
}

/// The tools of Nexus's app server whose calls the subsession's card says instead. They always concern the caller's
/// own subsessions, so the row needs no reading of its input.
pub fn said_by_card(tool: &str) -> bool {
    let tool = tool.strip_prefix("mcp__nexus_app__").unwrap_or(tool);
    matches!(tool, "wait_sessions" | "message_session")
}

/// The rows of a transcript as cards and single rows.
pub fn entries(rows: &[Row]) -> Vec<Entry> {
    entries_in(rows, &|text| text.to_string())
}

/// [`entries`] in another language: `words` gives each English phrase of a label in it
/// ([`work_folds::fold_summary_in`]).
pub fn entries_in(rows: &[Row], words: &dyn Fn(&'static str) -> String) -> Vec<Entry> {
    // The last row of the agent's work. A run that reaches it is still going on.
    let tail = rows.iter().rposition(|row| *row != Row::Message);
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        if !in_run(&rows[at]) {
            out.push(Entry::Row(at));
            at += 1;
            continue;
        }
        let end = rows[at..]
            .iter()
            .position(|row| !in_run(row))
            .map_or(rows.len(), |len| at + len);
        run(rows, at..end, tail.is_some_and(|tail| tail < end), words, &mut out);
        at = end;
    }
    out
}

fn in_run(row: &Row) -> bool {
    matches!(row, Row::Thought | Row::Call { .. })
}

/// The entries of one run of steps. `live`: the agent's work ends with it.
fn run(
    rows: &[Row],
    range: std::ops::Range<usize>,
    live: bool,
    words: &dyn Fn(&'static str) -> String,
    out: &mut Vec<Entry>,
) {
    // The run's steps that show, by their place in `rows`.
    let members: Vec<usize> = range
        .filter(|&at| !matches!(rows[at], Row::Call { tool, .. } if hidden_tool(tool)))
        .collect();
    let last = members.last();
    let steps: Vec<Step> = members
        .iter()
        .map(|at| match rows[*at] {
            Row::Call { tool, failed, marked } => Step::Call {
                name: tool.to_string(),
                running: live && Some(at) == last,
                failed,
                marked,
            },
            _ => Step::Thinking,
        })
        .collect();
    let at = |steps: std::ops::Range<usize>| members[steps].to_vec();
    for card in work_folds::cards(&steps, live) {
        let (range, parts) = match card {
            work_folds::Card::Tools { steps, parts, .. } if steps.len() > 1 => (steps, parts),
            work_folds::Card::Tools { steps, .. } | work_folds::Card::Agents(steps) => {
                out.extend(at(steps).into_iter().map(Entry::Row));
                continue;
            }
            work_folds::Card::Plan(step) => {
                out.push(Entry::Row(members[step]));
                continue;
            }
        };
        let parts: Vec<Part> = parts
            .into_iter()
            .map(|part| match part {
                Segment::Step(step) => Part::Step(members[step]),
                Segment::Fold(fold) => Part::Fold(Fold {
                    label: work_folds::fold_summary_in(&steps[fold.clone()], words),
                    failed: work_folds::fold_failures(&steps[fold.clone()]),
                    rows: at(fold),
                }),
            })
            .collect();
        let early = parts.len().saturating_sub(RUN_TAIL);
        out.push(Entry::Card(Card {
            label: work_folds::fold_summary_in(&steps[range.clone()], words),
            failed: work_folds::fold_failures(&steps[range.clone()]),
            rows: at(range),
            earlier: (early > 0).then(|| Earlier {
                parts: early,
                steps: parts[..early].iter().map(|part| part.rows().len()).sum(),
            }),
            parts,
        }));
    }
}
