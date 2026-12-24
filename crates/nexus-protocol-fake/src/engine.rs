//! The fake engine: each session's stored events, and what they say now: the open prompts, the turns, the text that
//! streams. Events stay JSON, so a scenario can store a kind this crate does not know.

use std::collections::BTreeMap;

use nexus_protocol::conformance::SetupTool;
use serde_json::{Map, Value, json};

use crate::queue::Message;
use crate::related::Origin;
use crate::requests::Asks;
use crate::terminals::Terminal;
use crate::workspace::Workspace;

/// One session.
#[derive(Debug, Clone)]
pub struct Session {
    pub row: Map<String, Value>,
    /// Stored events: `{seq, at, turn?, event}`, `seq` from 1 with no gaps.
    pub events: Vec<Value>,
    /// Streamed text by message id, in the order it started.
    pub partials: Vec<(String, String)>,
    /// Open prompts by request id, in the order they opened.
    pub prompts: Vec<(String, Value)>,
    pub turns: BTreeMap<String, Value>,
    /// The turn that runs now.
    pub running: Option<String>,
    /// The messages that wait, in order.
    pub(crate) queue: Vec<Message>,
    /// A person sent a waiting message now: the queue goes on, however the turn ends.
    pub(crate) now: bool,
    /// What the agent asks the person for, and what it did that can be undone.
    pub(crate) asks: Asks,
    /// The last top-level text of each turn: its result.
    last_text: BTreeMap<String, String>,
    pub workspace: Workspace,
    pub terminals: Vec<Terminal>,
    pub tools: Vec<SetupTool>,
    /// The URLs of its linked pull requests, the latest last.
    pub pull_requests: Vec<String>,
    /// Remote control does not include it: it stays on its computer.
    pub not_included: bool,
    /// The session it comes from. None: a person started it.
    pub(crate) origin: Option<Origin>,
}

impl Session {
    pub fn new(row: Map<String, Value>, workspace: Workspace) -> Self {
        Session {
            row,
            events: Vec::new(),
            partials: Vec::new(),
            prompts: Vec::new(),
            turns: BTreeMap::new(),
            running: None,
            queue: Vec::new(),
            now: false,
            asks: Asks::default(),
            last_text: BTreeMap::new(),
            workspace,
            terminals: Vec::new(),
            tools: Vec::new(),
            pull_requests: Vec::new(),
            not_included: false,
            origin: None,
        }
    }

    /// The session's computer is not connected to Gateway.
    pub fn offline(&self) -> bool {
        self.row["where"]["online"] == false
    }

    pub fn head(&self) -> u64 {
        self.events.len() as u64
    }

    /// The row with the counts this state gives.
    pub fn row(&self) -> Value {
        let mut row = self.row.clone();
        // Only a list that asks for them has them.
        row.remove("details");
        row.insert("busy".into(), self.running.is_some().into());
        row.insert("openPrompts".into(), self.prompts.len().into());
        row.insert("queued".into(), self.queue.len().into());
        Value::Object(row)
    }

    /// Where people put the session, when its row says it.
    pub fn listing(&mut self) -> Option<&mut Map<String, Value>> {
        self.row.get_mut("listing").and_then(Value::as_object_mut)
    }

    /// Back in the active list, when it was settled.
    pub fn unsettle(&mut self) {
        if let Some(listing) = self.listing() {
            listing.insert("settled".into(), false.into());
        }
    }

    pub fn prompts(&self) -> Value {
        Value::Array(self.prompts.iter().map(|(_, prompt)| prompt.clone()).collect())
    }

    pub fn partials(&self) -> Value {
        Value::Array(
            self.partials
                .iter()
                .map(|(id, text)| json!({"id": id, "text": text}))
                .collect(),
        )
    }

    /// The messages that wait, as `sessionLive` and `sessionQueue` say them.
    pub fn queue(&self) -> Value {
        let said = |message: &Message| json!({"turn": message.id, "text": message.text, "held": message.held()});
        Value::Array(self.queue.iter().map(said).collect())
    }

    /// The turn that runs now, or null.
    pub fn current(&self) -> Value {
        self.running
            .as_ref()
            .and_then(|id| self.turns.get(id))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Stores an event with the next seq at time `at`, applies it, and answers the stored event.
    pub fn store(&mut self, event: Value, turn: Option<String>, at: &str) -> Value {
        let kind = event.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned();
        let field = |name: &str| event.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let turn = turn.or_else(|| {
            (kind == "turnStart")
                .then(|| field("turnId"))
                .or_else(|| self.running.clone())
        });
        let mut stored = json!({"seq": self.head() + 1, "at": at, "event": event});
        if let Some(turn) = &turn {
            stored["turn"] = turn.clone().into();
        }
        // A chat is kept as messages: the question is one, and the whole answer is the next. A tool that only started is
        // in none yet.
        let started = kind == "tool" && event.get("input") == Some(&json!({}));
        if self.row.get("kind").is_some_and(|kind| kind == "chat") && event.get("turnId").is_none() && !started {
            let message = match turn.as_ref().filter(|_| kind != "user") {
                Some(turn) => format!("msg_{turn}"),
                None => format!("msg_{}", self.head() + 1),
            };
            stored["messageId"] = message.into();
        }
        if matches!(kind.as_str(), "turnEnd" | "approval") {
            self.row.insert("attentionAt".into(), at.into());
        }
        match kind.as_str() {
            "turnStart" => {
                let id = field("turnId");
                self.turns
                    .insert(id.clone(), json!({"id": id, "state": "running", "startedAt": at}));
                self.queue.retain(|queued| queued.id != id);
                self.running = Some(id);
                self.row.remove("background");
                self.unsettle();
            }
            "turnEnd" => self.end_turn(&field("turnId"), &event, at),
            "text" => {
                let id = field("id");
                self.partials.retain(|(partial, _)| *partial != id);
                if let Some(turn) = &turn
                    && event.get("parent").is_none_or(Value::is_null)
                {
                    self.last_text.insert(turn.clone(), field("text"));
                }
            }
            "approval" => {
                // An agent that says no more than the tool's name writes `"description": null`.
                let said = event.get("description").filter(|text| !text.is_null());
                let summary = said.or_else(|| event.get("tool")).cloned();
                let mut prompt = json!({
                    "requestId": field("requestId"),
                    "kind": "approval",
                    "summary": summary.unwrap_or_else(|| "".into()),
                    "options": [
                        {"decision": "allow", "label": "Allow"},
                        {"decision": "allowSession", "label": "Allow for this session"},
                        {"decision": "deny", "label": "Deny"},
                    ],
                });
                if event.get("feature").is_some() {
                    prompt["kind"] = "ui".into();
                    prompt["feature"] = event["feature"].clone();
                    prompt["options"] = json!([{"decision": "deny", "label": "Deny"}]);
                }
                self.prompts.push((field("requestId"), prompt));
                if let Some(listing) = self.listing() {
                    listing.remove("snoozedUntil");
                }
            }
            "modeChanged" => {
                self.row.insert("mode".into(), field("mode").into());
            }
            "approvalResolved" => {
                let id = field("requestId");
                self.prompts.retain(|(open, _)| *open != id);
            }
            _ => {}
        }
        self.events.push(stored.clone());
        stored
    }

    fn end_turn(&mut self, id: &str, event: &Value, at: &str) {
        let state = match event.get("status").and_then(Value::as_str) {
            Some("completed") => "done",
            Some("interrupted") => "interrupted",
            _ => "failed",
        };
        let mut result = json!({"text": self.last_text.get(id)});
        if let Some(cost) = event.get("costUsd").filter(|cost| cost.is_number()) {
            result["costUsd"] = cost.clone();
        }
        let turn = self.turns.entry(id.to_owned()).or_insert_with(|| json!({"id": id}));
        turn["state"] = state.into();
        turn["endedAt"] = at.into();
        turn["result"] = result;
        if self.running.as_deref() == Some(id) {
            self.running = None;
        }
    }

    /// Applies a delta: no offset sets the whole text, an offset in UTF-16 units replaces the text after it, and empty
    /// text with no offset removes the partial.
    pub fn delta(&mut self, id: &str, text: &str, offset: Option<u64>) {
        let at = self.partials.iter().position(|(partial, _)| partial == id);
        let whole = match offset {
            None if text.is_empty() => {
                if let Some(at) = at {
                    self.partials.remove(at);
                }
                return;
            }
            None => text.to_owned(),
            Some(offset) => {
                let old = at.map(|at| self.partials[at].1.as_str()).unwrap_or_default();
                let kept: Vec<u16> = old
                    .encode_utf16()
                    .take(usize::try_from(offset).unwrap_or(usize::MAX))
                    .collect();
                String::from_utf16_lossy(&kept) + text
            }
        };
        match at {
            Some(at) => self.partials[at].1 = whole,
            None => self.partials.push((id.to_owned(), whole)),
        }
    }
}

#[cfg(test)]
mod tests {
    use nexus_protocol::conformance::SetupWorkspace;

    use super::*;

    #[test]
    fn a_delta_offset_counts_utf16_units() {
        let mut session = Session::new(Map::new(), Workspace::new(&SetupWorkspace::default(), ""));
        session.delta("m", "a😀b", None);
        // "a" is one unit and the emoji is two, so offset 3 keeps "a😀".
        session.delta("m", "c", Some(3));
        assert_eq!(session.partials, vec![("m".to_owned(), "a😀c".to_owned())]);
        session.delta("m", "", None);
        assert!(session.partials.is_empty());
    }
}
