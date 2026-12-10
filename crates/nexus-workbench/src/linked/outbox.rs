//! A session's messages to other sessions after `message_session` took them: rewrite or take back one that still
//! waits in the recipient's queue (`edit_message`), and see how far one got (`message_status`).
//!
//! A message is the recipient's `User` row (`message_id`, its seq) written by the caller. Only the session that wrote
//! it may change it, and only while it waits behind the recipient's turn: the agent has not had it yet.

use serde::Serialize;

use super::messages::{parent_lead, peer_lead};
use super::results::{FORGED, RESULTS_HEADER};
use super::{MAX_PROMPT, OrchCode, OrchError, refuse};
use crate::Workbench;
use crate::event::{Sender, WbEvent};
use crate::queued_delivery::{Delivery, Queue};
use crate::store::ThreadRecord;

/// How far a message got (`message_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageProgress {
    /// It waits behind the recipient's current turn. It can still be edited or cancelled.
    Queued,
    /// The recipient's agent has it.
    Delivered,
    /// The recipient's agent confirmed it read it.
    Read,
    /// The sender or the person took it back before the agent had it.
    Cancelled,
    /// The recipient stopped before its agent had it.
    Dropped,
}

/// A change to a waiting message (`edit_message`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageEdit {
    Rewrite(String),
    Cancel,
}

impl Workbench {
    /// Rewrites, or takes back, message `message_id` that `caller_id` sent session `target_id`, while it still waits
    /// in that session's queue. A cancelled message gives back the automatic turn it counted.
    ///
    /// Refused: the caller's own checks (`org_mismatch`, `off`); not a message this session sent (`not_your_session`);
    /// one the agent already has, or bad text (`bad_input`).
    pub fn edit_message(
        &self,
        caller_id: &str,
        target_id: &str,
        message_id: i64,
        edit: MessageEdit,
    ) -> Result<(), OrchError> {
        let caller = self.orchestrating_parent(caller_id)?;
        let target = self.message_target(&caller, target_id)?;
        self.sent_by(caller_id, target_id, message_id)?;
        let not_waiting = |error: String| OrchError::new(OrchCode::BadInput, error);
        match edit {
            MessageEdit::Rewrite(text) => {
                let text = text.trim();
                if text.is_empty() || text.chars().count() > MAX_PROMPT {
                    return refuse(
                        OrchCode::BadInput,
                        format!("A message has 1 to {MAX_PROMPT} characters."),
                    );
                }
                if text.starts_with(RESULTS_HEADER) {
                    return refuse(OrchCode::BadInput, FORGED);
                }
                let lead = if target.summary.parent_thread_id.as_deref() == Some(caller_id) {
                    parent_lead(&caller.summary.title)
                } else {
                    peer_lead(&caller.summary)
                };
                self.queue_edit_as(target_id, message_id, text, &lead)
                    .map_err(not_waiting)
            }
            MessageEdit::Cancel => {
                self.queue_cancel(target_id, message_id).map_err(not_waiting)?;
                let mut roots = vec![self.root_of(&caller)?];
                let target_root = self.root_of(&target)?;
                if !roots.contains(&target_root) {
                    roots.push(target_root);
                }
                for root in roots {
                    self.give_back_turn(&root);
                }
                Ok(())
            }
        }
    }

    /// How far message `message_id`, which `caller_id` sent session `target_id`, got.
    ///
    /// Refused: the caller's own checks (`org_mismatch`, `off`); not a message this session sent (`not_your_session`).
    pub fn message_status(
        &self,
        caller_id: &str,
        target_id: &str,
        message_id: i64,
    ) -> Result<MessageProgress, OrchError> {
        let caller = self.orchestrating_parent(caller_id)?;
        self.message_target(&caller, target_id)?;
        self.sent_by(caller_id, target_id, message_id)?;
        let events: Vec<(i64, i64, WbEvent)> = self
            .reader()
            .events_after(target_id, 0)?
            .into_iter()
            .map(|row| (row.seq, row.at, row.event))
            .collect();
        Ok(progress(&Queue::of(&events), message_id))
    }

    /// The session `target_id` the caller may reach: its direct child, or a peer it may message.
    fn message_target(&self, caller: &ThreadRecord, target_id: &str) -> Result<ThreadRecord, OrchError> {
        match self.direct_child(&caller.summary.id, target_id) {
            Ok(child) => Ok(child),
            Err(_) => self.other_session(caller, target_id),
        }
    }

    /// Refused unless row `message_id` of session `target_id` is a message `caller_id` wrote.
    fn sent_by(&self, caller_id: &str, target_id: &str, message_id: i64) -> Result<(), OrchError> {
        let row = self
            .reader()
            .events_after(target_id, message_id.saturating_sub(1))?
            .into_iter()
            .next()
            .filter(|row| row.seq == message_id);
        let mine = matches!(
            row.map(|row| row.event),
            Some(WbEvent::User { from: Some(Sender::Session { thread_id, .. }), .. }) if thread_id == caller_id
        );
        if mine {
            Ok(())
        } else {
            refuse(
                OrchCode::NotYourSession,
                "That message is not one this session sent to that session.",
            )
        }
    }
}

/// Where message `seq` stands in a session's queue.
fn progress(queue: &Queue, seq: i64) -> MessageProgress {
    if queue.cancelled.contains(&seq) {
        return MessageProgress::Cancelled;
    }
    match queue.delivery.get(&seq) {
        Some(Delivery::Queued) => MessageProgress::Queued,
        Some(Delivery::Read { .. }) => MessageProgress::Read,
        Some(Delivery::Dropped) => MessageProgress::Dropped,
        // A message that found the session idle started its turn: the agent had it at once.
        Some(Delivery::Sent) | None => MessageProgress::Delivered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fold(events: serde_json::Value) -> Queue {
        let events: Vec<WbEvent> = serde_json::from_value(events).expect("wire events");
        let rows: Vec<(i64, i64, WbEvent)> = events
            .into_iter()
            .enumerate()
            .map(|(index, event)| (index as i64, index as i64, event))
            .collect();
        Queue::of(&rows)
    }

    #[test]
    fn progress_follows_the_queue() {
        let from = json!({"kind": "session", "threadId": "t_a", "title": "A"});
        let user = |text: &str| json!({"kind": "user", "text": text});
        let peer = json!({"kind": "user", "text": "Check", "from": from});
        let start = json!({"kind": "turnStart", "turnId": "t"});
        let end =
            json!({"kind":"turnEnd","turnId":"t","status":"completed","durationMs":1,"costUsd":null,"error":null});
        let queued = fold(json!([user("a"), start, peer]));
        assert_eq!(progress(&queued, 2), MessageProgress::Queued);
        let delivered = fold(json!([user("a"), start, peer, end, start]));
        assert_eq!(progress(&delivered, 2), MessageProgress::Delivered);
        let read = fold(json!([user("a"), start, peer, end, start, {"kind": "read", "seq": 2}]));
        assert_eq!(progress(&read, 2), MessageProgress::Read);
        let cancelled = fold(json!([user("a"), start, peer, {"kind": "queueCancel", "seq": 2}]));
        assert_eq!(progress(&cancelled, 2), MessageProgress::Cancelled);
        let idle = fold(json!([peer, start]));
        assert_eq!(progress(&idle, 0), MessageProgress::Delivered);
    }
}
