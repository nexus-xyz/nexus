//! What a transcript says once read, apart from how it is drawn: where each sub-agent sits, how deep a block shows when
//! one is focused, and whether a message was read.

use std::collections::{BTreeMap, HashMap};

use nexus_session_types::event::TurnStatus;

use crate::code_blocks::Block;

/// Where a sub-agent sits in the blocks: its row's index, its end's, and whether it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentAt {
    pub row: usize,
    pub end: usize,
    pub running: bool,
}

/// Whether `block` draws, and at what depth, when the transcript shows sub-agent `focus`'s part only (None: the whole
/// session). `open`: whether a sub-agent's row is open. The focused agent's own row is the lead's message to it, at 0.
pub fn place_in_focus(block: &Block, focus: Option<&str>, open: impl Fn(&str) -> bool) -> Option<usize> {
    let path = block.path();
    let Some(focus) = focus else {
        return path.iter().all(|call| open(call)).then_some(path.len());
    };
    if matches!(block.inner(), Block::Agent(row) if row.call_id == focus) {
        return Some(0);
    }
    let at = path.iter().position(|call| call == focus)?;
    path[at + 1..]
        .iter()
        .all(|call| open(call))
        .then_some(path.len() - at - 1)
}

/// Every sub-agent in `blocks`, by its call.
pub fn agents_at(blocks: &[Block]) -> HashMap<String, AgentAt> {
    let mut agents: HashMap<String, AgentAt> = HashMap::new();
    for (ix, block) in blocks.iter().enumerate() {
        match block.inner() {
            Block::Agent(row) => {
                agents.insert(
                    row.call_id.clone(),
                    AgentAt {
                        row: ix,
                        end: ix,
                        running: row.running(),
                    },
                );
            }
            Block::AgentEnd(end) => {
                if let Some(at) = agents.get_mut(&end.call_id) {
                    at.end = ix;
                }
            }
            _ => {}
        }
    }
    agents
}

/// Where a message the person sent stands with the agent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Receipt {
    /// In the transcript, not read yet.
    Sent,
    /// Read, at that time when the agent said so. An agent that never says (the Nexus agent, older logs) read it
    /// once it answered after it.
    Read(Option<i64>),
}

/// Message `seq`'s receipt: read when the agent said so (`read::Transcript::reads`) or answered after it.
pub fn receipt_of(seq: i64, reads: &BTreeMap<i64, i64>, blocks: &[Block]) -> Receipt {
    if let Some(at) = reads.get(&seq) {
        return Receipt::Read(Some(*at));
    }
    let answered = blocks
        .iter()
        .skip_while(|block| !matches!(block, Block::User { seq: at, .. } if *at == seq))
        .skip(1)
        .any(|block| {
            matches!(
                block,
                Block::Text(_)
                    | Block::Thinking(..)
                    | Block::Tool { .. }
                    | Block::Turn {
                        status: TurnStatus::Completed,
                        ..
                    }
            )
        });
    if answered { Receipt::Read(None) } else { Receipt::Sent }
}
