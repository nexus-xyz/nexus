//! How a subsession's block lays out in its parent's transcript, as plain rules: whether it is open, what its task
//! card quotes, the line that counts its tools, the sentence it last said, and which actions sit in its row and which
//! in its ⋯ menu. The block (`subsession_card.rs`) only draws what these say. The tests are in `block_tests.rs`.

use serde_json::Value;

use super::rules::{CardState, SubsessionCardAction};

/// Whether a block is open when the person has not folded or opened it: a child that runs or needs the person is
/// open, and so is the newest finished one. Older finished children fold to their head row.
pub fn opens_by_default(state: CardState, newest_finished: bool) -> bool {
    state.is_live() || newest_finished
}

/// Of the blocks in transcript order, `(row, finished)`, the row of the last finished one: it stays open.
pub fn newest_finished(blocks: impl IntoIterator<Item = (usize, bool)>) -> Option<usize> {
    blocks
        .into_iter()
        .filter(|&(_, finished)| finished)
        .map(|(row, _)| row)
        .max()
}

/// The task the parent wrote, from its `start_session` call's input, on one line. None when the call has no prompt.
pub fn prompt_of(input: &Value) -> Option<String> {
    let prompt = input.get("prompt")?.as_str()?;
    let line = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// About two lines of the task card at the transcript's width: a longer prompt folds to two lines, with "Show more".
pub const PROMPT_TWO_LINES: usize = 180;

/// Whether the task card folds `prompt` to two lines.
pub fn prompt_folds(prompt: &str) -> bool {
    prompt.chars().count() > PROMPT_TWO_LINES
}

/// The fold under the task card: "Used 8 tools". None before the child used one.
pub fn tools_line(count: u64) -> Option<String> {
    match count {
        0 => None,
        1 => Some("Used 1 tool".to_string()),
        n => Some(format!("Used {n} tools")),
    }
}

/// The most of the child's last words the block shows.
pub const SAID_CHARS: usize = 160;

/// What the child last said, as the block's status sentence: the last line of its last message, without Markdown's
/// heading or list marks, cut at [`SAID_CHARS`]. None for an empty message.
pub fn said_line(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())?
        .trim_start_matches(['#', '-', '*', '>'])
        .trim();
    if line.is_empty() {
        return None;
    }
    Some(if line.chars().count() > SAID_CHARS {
        let cut: String = line.chars().take(SAID_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        line.to_string()
    })
}

/// A block's actions, split between its row of buttons and its ⋯ menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Placed {
    pub row: Vec<SubsessionCardAction>,
    pub more: Vec<SubsessionCardAction>,
}

/// Where each of `actions` (`rules::actions`) goes. A running child's Open is its task card's link, so its row keeps
/// Message and Stop. A finished child keeps Merge, Review diff and Open PR in its row; Open and Discard go in ⋯, since
/// Discard archives the child (its branch stays) and is the action least often wanted. A child that needs the person
/// keeps every answer in its row.
pub fn place(state: CardState, actions: &[SubsessionCardAction]) -> Placed {
    use SubsessionCardAction::*;
    match state {
        CardState::Running => Placed {
            row: actions.iter().copied().filter(|&action| action != Open).collect(),
            more: Vec::new(),
        },
        CardState::Needs => Placed {
            row: actions.to_vec(),
            more: Vec::new(),
        },
        CardState::Completed | CardState::Failed | CardState::Stopped => {
            let mut more = vec![Open];
            more.extend(actions.iter().copied().filter(|&action| action == Discard));
            Placed {
                row: actions.iter().copied().filter(|&action| action != Discard).collect(),
                more,
            }
        }
    }
}

#[cfg(test)]
#[path = "block_tests.rs"]
mod tests;
