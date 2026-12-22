//! The messages the person sent that the chat's events do not tell of yet: on their way, or waiting for their turn.

use gpui_kit::SharedString;
use nexus_protocol::session::{EventBody, StoredEvent};
use nexus_protocol::wire::Seq;
use nexus_session_types::event::WbEvent;

/// One message, until its own event arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// The `idempotencyKey` it goes with, each time it goes.
    pub key: String,
    pub text: SharedString,
    /// Its turn, once the server took it.
    pub turn: Option<String>,
    /// It waits for the turn that runs.
    pub waits: bool,
    /// The last event before it: an older message with the same words is another one.
    after: Seq,
}

#[derive(Debug, Default)]
pub struct Outbox {
    sent: Vec<Sent>,
    /// The messages that wait and whose own event is here, each with that event: a Code session's log has a message
    /// from the moment it waits. They go with their turn.
    logged: Vec<(Seq, Sent)>,
    read: Seq,
}

impl Outbox {
    /// Adds a message. `waits`: a turn runs, so the server will put it in the queue.
    pub fn push(&mut self, key: String, text: SharedString, waits: bool) {
        self.sent.push(Sent {
            key,
            text,
            turn: None,
            waits,
            after: self.read,
        });
    }

    /// The server took it: `turn` is its turn, and `queued` says that it waits.
    pub fn accepted(&mut self, key: &str, turn: String, queued: bool) {
        let logged = self.logged.iter_mut().map(|(_, sent)| sent);
        if let Some(sent) = self.sent.iter_mut().chain(logged).find(|sent| sent.key == key) {
            sent.turn = Some(turn);
            sent.waits = queued;
        }
        self.logged.retain(|(_, sent)| sent.waits);
    }

    pub fn get(&self, key: &str) -> Option<&Sent> {
        let logged = self.logged.iter().map(|(_, sent)| sent);
        self.sent.iter().chain(logged).find(|sent| sent.key == key)
    }

    /// The message the event `seq` tells of, while it waits.
    pub fn logged(&self, seq: i64) -> Option<&Sent> {
        let told = |(at, _): &&(Seq, Sent)| i64::try_from(at.0) == Ok(seq);
        self.logged.iter().find(told).map(|(_, sent)| sent)
    }

    pub fn keys(&self) -> Vec<String> {
        self.sent.iter().map(|sent| sent.key.clone()).collect()
    }

    /// Takes a message out: the server refused it, or the person took it back.
    pub fn take(&mut self, key: &str) -> Option<Sent> {
        if let Some(at) = self.sent.iter().position(|sent| sent.key == key) {
            return Some(self.sent.remove(at));
        }
        let at = self.logged.iter().position(|(_, sent)| sent.key == key)?;
        Some(self.logged.remove(at).1)
    }

    pub fn take_all(&mut self) -> Vec<Sent> {
        std::mem::take(&mut self.sent)
    }

    pub fn is_empty(&self) -> bool {
        self.sent.is_empty()
    }

    /// Drops what the new events tell of: a message with its words, or its turn. The words come first, so a message
    /// never shows twice.
    pub fn settle(&mut self, events: &[StoredEvent]) {
        let last = events.last().map_or(Seq(0), |event| event.seq);
        // The store started over: its events come again, and the old ones are not these messages.
        let from = if last < self.read { last } else { self.read };
        let new = events.partition_point(|event| event.seq <= from);
        for stored in &events[new..] {
            let EventBody::Known(event) = &stored.event else {
                continue;
            };
            let told = match &**event {
                WbEvent::User { text, .. } => {
                    let same = |sent: &Sent| sent.after < stored.seq && sent.text.trim() == text.trim();
                    self.sent.iter().position(same)
                }
                WbEvent::TurnStart { turn_id } => {
                    let starts = |sent: &Sent| sent.turn.as_ref() == Some(turn_id);
                    self.logged.retain(|(_, sent)| !starts(sent));
                    self.sent.iter().position(starts)
                }
                _ => None,
            };
            if let Some(at) = told {
                let sent = self.sent.remove(at);
                if sent.waits && matches!(**event, WbEvent::User { .. }) {
                    self.logged.push((stored.seq, sent));
                }
            }
        }
        self.read = last;
    }

    /// The messages on their way: they show at the end of the transcript.
    pub fn on_their_way(&self) -> impl Iterator<Item = &Sent> {
        self.sent.iter().filter(|sent| !sent.waits)
    }

    /// The messages that wait, in order.
    pub fn waiting(&self) -> impl Iterator<Item = &Sent> {
        self.sent.iter().filter(|sent| sent.waits)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn event(seq: u64, event: Value) -> StoredEvent {
        serde_json::from_value(json!({"seq": seq, "at": "2026-12-21T07:00:00Z", "event": event})).expect("an event")
    }

    fn texts(outbox: &Outbox) -> Vec<&str> {
        outbox.sent.iter().map(|sent| sent.text.as_ref()).collect()
    }

    #[test]
    fn a_message_goes_once_its_own_event_is_here() {
        let mut outbox = Outbox::default();
        let mut events = vec![event(1, json!({"kind": "user", "text": "Go on"}))];
        outbox.settle(&events);
        outbox.push("k1".into(), "Go on".into(), false);
        outbox.push("k2".into(), "Go on".into(), true);
        outbox.settle(&events);
        assert_eq!(
            texts(&outbox),
            ["Go on", "Go on"],
            "the first event is an older message"
        );
        events.push(event(2, json!({"kind": "user", "text": "Go on"})));
        outbox.settle(&events);
        assert_eq!(texts(&outbox), ["Go on"], "one event is one message");
        outbox.accepted("k2", "tu_2".into(), true);
        assert_eq!(outbox.waiting().count(), 1);
        events.push(event(3, json!({"kind": "turnStart", "turnId": "tu_2"})));
        outbox.settle(&events);
        assert!(outbox.is_empty(), "its turn started");
    }

    #[test]
    fn a_message_logged_while_it_waits_can_still_change_until_its_turn() {
        let mut outbox = Outbox::default();
        outbox.push("k1".into(), "Then the docs".into(), true);
        let mut events = vec![event(1, json!({"kind": "user", "text": "Then the docs"}))];
        outbox.settle(&events);
        assert_eq!(outbox.waiting().count(), 0, "the log shows it now");
        assert_eq!(outbox.logged(1).map(|sent| sent.key.as_str()), Some("k1"));
        outbox.accepted("k1", "tu_2".into(), true);
        let turn = outbox.get("k1").and_then(|sent| sent.turn.as_deref());
        assert_eq!(turn, Some("tu_2"), "its answer came after its event");
        events.push(event(2, json!({"kind": "turnStart", "turnId": "tu_2"})));
        outbox.settle(&events);
        assert!(outbox.logged(1).is_none(), "its turn started");
    }

    #[test]
    fn a_store_that_starts_over_does_not_eat_a_message() {
        let mut outbox = Outbox::default();
        let events: Vec<StoredEvent> = (1..=2)
            .map(|seq| event(seq, json!({"kind": "user", "text": "Go on"})))
            .collect();
        outbox.settle(&events);
        outbox.push("k1".into(), "Go on".into(), false);
        outbox.settle(&[]);
        outbox.settle(&events);
        assert_eq!(texts(&outbox), ["Go on"]);
        outbox.settle(&[
            events[0].clone(),
            events[1].clone(),
            event(3, json!({"kind": "user", "text": "Go on"})),
        ]);
        assert!(outbox.is_empty());
    }
}
