use crate::store::ThreadRecord;

use super::{End, Workbench};

pub(super) struct ReplyChain {
    pub parent_end: Option<i64>,
    pub earlier: Vec<End>,
}

impl Workbench {
    /// Follow consecutive watch turns back to the parent's message. A receipt limits the
    /// text to join, but an earlier turn can still establish who started the chain.
    pub(super) fn watch_reply_chain(&self, record: &ThreadRecord, end: &End) -> crate::Result<ReplyChain> {
        let mut chain = ReplyChain {
            parent_end: None,
            earlier: Vec::new(),
        };
        let Some(parent) = &record.summary.parent_thread_id else {
            return Ok(chain);
        };
        let id = &record.summary.id;
        let reader = self.reader();
        let mut turn = end.clone();
        loop {
            if reader.has_parent_message(id, parent, turn.after, turn.seq)? {
                chain.parent_end = Some(turn.seq);
                return Ok(chain);
            }
            if turn.after == 0 || !reader.is_watch_turn(id, turn.after, turn.seq)? {
                chain.earlier.clear();
                return Ok(chain);
            }
            let Some(previous) = self.turn_end_through(id, turn.after)? else {
                chain.earlier.clear();
                return Ok(chain);
            };
            if previous.seq > record.delivered_seq {
                chain.earlier.push(previous.clone());
            }
            turn = previous;
        }
    }
}
