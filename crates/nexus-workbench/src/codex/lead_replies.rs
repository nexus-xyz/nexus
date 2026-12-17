//! Settlement of a lead reply when Codex completes its item.

use serde_json::Value;

use super::{Driver, Turn, text};
use crate::driver::Out;
use crate::event::WbEvent;

pub(super) enum LeadReply {
    Streaming(String),
    Withdrawn,
}

enum ReplyScope {
    Current,
    OtherTurn,
    Unscoped,
}

impl Driver {
    fn lead_reply_scope(&self, params: &Value) -> ReplyScope {
        match (
            &self.turn,
            params.get("threadId").and_then(Value::as_str),
            params.get("turnId").and_then(Value::as_str),
        ) {
            (Turn::Running { id }, Some(thread), Some(turn)) if Some(thread) == self.thread.as_deref() => {
                if turn == id {
                    ReplyScope::Current
                } else {
                    ReplyScope::OtherTurn
                }
            }
            (Turn::Idle | Turn::Starting { .. } | Turn::Running { .. }, _, _) => ReplyScope::Unscoped,
        }
    }

    pub(super) fn lead_reply_delta(&mut self, params: &Value) -> Vec<Out> {
        match self.lead_reply_scope(params) {
            ReplyScope::OtherTurn => return vec![],
            ReplyScope::Current | ReplyScope::Unscoped => {}
        }
        let id = text(params.get("itemId"));
        let reply = self
            .lead_replies
            .entry(id.clone())
            .or_insert_with(|| LeadReply::Streaming(String::new()));
        match reply {
            LeadReply::Streaming(so_far) => {
                so_far.push_str(params.get("delta").and_then(Value::as_str).unwrap_or_default());
                vec![Out::Delta {
                    id,
                    text: so_far.clone(),
                    parent: None,
                }]
            }
            LeadReply::Withdrawn => vec![],
        }
    }

    pub(super) fn complete_lead_reply(&mut self, params: &Value) -> Vec<Out> {
        let Some(reply) = params.pointer("/item/text").and_then(Value::as_str) else {
            return vec![];
        };
        let id = text(params.pointer("/item/id"));
        if !reply.trim().is_empty() {
            if matches!(self.lead_replies.get(&id), Some(LeadReply::Streaming(_))) {
                self.lead_replies.remove(&id);
            }
            return vec![Out::Event(WbEvent::Text {
                id,
                text: reply.into(),
                parent: None,
            })];
        }
        if id.is_empty() || !matches!(self.lead_reply_scope(params), ReplyScope::Current) {
            return vec![];
        }
        match self.lead_replies.insert(id.clone(), LeadReply::Withdrawn) {
            Some(LeadReply::Streaming(_)) => vec![Out::WithdrawDraft { id, parent: None }],
            Some(LeadReply::Withdrawn) | None => vec![],
        }
    }
}
