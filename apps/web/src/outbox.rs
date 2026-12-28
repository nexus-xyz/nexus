//! The messages the person sent that the chat's events do not tell of yet: on their way, or waiting for their turn.

use gpui_kit::SharedString;
use nexus_protocol::session::{EventBody, QueuedMessage, StoredEvent};
use nexus_protocol::wire::Seq;
use nexus_session_types::event::WbEvent;
use nexus_view_models::waiting::goes_with_resume;

use crate::images::{Attached, Message};
use crate::notice;

/// One message, until its own event arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// The `idempotencyKey` it goes with, each time it goes.
    pub key: String,
    pub text: SharedString,
    pub images: Vec<Attached>,
    /// Its images still go up, so no event is this message.
    uploading: bool,
    /// Its turn, once the server took it.
    pub turn: Option<String>,
    /// It waits for the turn that runs.
    pub waits: bool,
    /// The last event before it: an older message with the same words is another one.
    after: Seq,
}

impl Sent {
    /// What the person wrote, for the composer to have it back.
    pub fn message(self) -> Message {
        Message {
            text: self.text.to_string(),
            images: self.images,
        }
    }
}

/// A message that waits for the answer before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// Names it here: its turn, or the key it went with until the server took it.
    pub key: String,
    pub text: SharedString,
    /// The server has it, so it can change it.
    pub taken: bool,
    /// It waits until a person lets it go: the last answer did not finish, or the server could not start it.
    pub held: bool,
    /// It is held, and Resume lets it go: no person holds it.
    pub resumes: bool,
    /// Why the server could not start it.
    pub error: Option<SharedString>,
}

#[derive(Debug, Default)]
pub struct Outbox {
    sent: Vec<Sent>,
    /// The messages that wait and whose own event is here, each with that event: a Code session's log has a message
    /// from the moment it waits. They go with their turn.
    logged: Vec<(Seq, Sent)>,
    read: Seq,
    /// The messages that wait, from any app, as the server last said them. None: it does not say.
    queue: Option<Vec<QueuedMessage>>,
    /// Turns the person took back, until the server's list is without them.
    taken_back: Vec<String>,
}

impl Outbox {
    /// Adds a message. `waits`: a turn runs, so the server will put it in the queue.
    pub fn push(&mut self, key: String, message: Message, waits: bool) {
        self.sent.push(Sent {
            key,
            text: message.text.into(),
            uploading: !message.images.is_empty(),
            images: message.images,
            turn: None,
            waits,
            after: self.read,
        });
    }

    /// The server has its images, and the message goes out now.
    pub fn uploaded(&mut self, key: &str) {
        if let Some(sent) = self.sent.iter_mut().find(|sent| sent.key == key) {
            sent.uploading = false;
        }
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

    /// The messages that the server has not said it has.
    pub fn not_taken(&self) -> impl Iterator<Item = &Sent> {
        self.sent.iter().filter(|sent| sent.turn.is_none())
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
                    let same =
                        |sent: &Sent| !sent.uploading && sent.after < stored.seq && sent.text.trim() == text.trim();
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

    /// The server's list of what waits. It has the word on every message it took, so those leave the outbox: a message
    /// never shows twice, and one that another app took back goes.
    pub fn queued(&mut self, queue: Option<&[QueuedMessage]>) {
        if self.queue.as_deref() == queue {
            return;
        }
        if let Some(queue) = queue {
            self.sent.retain(|sent| !sent.waits || sent.turn.is_none());
            let known = self.queue.as_deref().unwrap_or_default();
            for message in queue.iter().filter(|message| !known.contains(message)) {
                // The list can come before the answer that names the turn: then its words name it.
                let same = |sent: &Sent| match &sent.turn {
                    Some(turn) => *turn == message.turn,
                    None => !sent.uploading && sent.text.trim() == message.text.trim(),
                };
                if let Some(at) = self.sent.iter().position(same) {
                    self.sent.remove(at);
                }
            }
            self.taken_back
                .retain(|turn| queue.iter().any(|message| message.turn == *turn));
        }
        self.queue = queue.map(<[_]>::to_vec);
    }

    /// The person took back the message with this turn. `false`: the server refused, so it waits as before.
    pub fn take_back(&mut self, turn: &str, taken: bool) {
        self.taken_back.retain(|taken| taken != turn);
        if taken {
            self.sent.retain(|sent| sent.turn.as_deref() != Some(turn));
            self.taken_back.push(turn.to_owned());
        }
    }

    /// The turn of the message that `key` names in [`waiting`](Self::waiting).
    pub fn turn(&self, key: &str) -> Option<String> {
        let mut queue = self.queue.iter().flatten();
        let queued = queue.find(|message| message.turn == key);
        queued
            .map(|message| message.turn.clone())
            .or_else(|| self.get(key)?.turn.clone())
    }

    /// Whether the server says what waits. If not, a Code session's log does.
    pub fn is_listed(&self) -> bool {
        self.queue.is_some()
    }

    /// The messages that wait, in order: the server's, then the ones it has not listed yet.
    pub fn waiting(&self) -> Vec<Waiting> {
        let queue = self.queue.iter().flatten();
        let queue = queue.filter(|message| !self.taken_back.contains(&message.turn));
        let listed = queue.map(|message| Waiting {
            key: message.turn.clone(),
            text: message.text.clone().into(),
            taken: true,
            held: message.held,
            resumes: goes_with_resume(message.held, message.held_by.as_ref()),
            error: message.error.as_ref().map(|error| notice::said(error).into()),
        });
        let sent = self.sent.iter().filter(|sent| sent.waits).map(|sent| Waiting {
            key: sent.key.clone(),
            text: sent.text.clone(),
            taken: sent.turn.is_some(),
            held: false,
            resumes: false,
            error: None,
        });
        listed.chain(sent).collect()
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
        outbox.push("k1".into(), "Go on".to_owned().into(), false);
        outbox.push("k2".into(), "Go on".to_owned().into(), true);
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
        assert_eq!(outbox.waiting().len(), 1);
        events.push(event(3, json!({"kind": "turnStart", "turnId": "tu_2"})));
        outbox.settle(&events);
        assert!(outbox.is_empty(), "its turn started");
    }

    #[test]
    fn a_message_logged_while_it_waits_can_still_change_until_its_turn() {
        let mut outbox = Outbox::default();
        outbox.push("k1".into(), "Then the docs".to_owned().into(), true);
        let mut events = vec![event(1, json!({"kind": "user", "text": "Then the docs"}))];
        outbox.settle(&events);
        assert_eq!(outbox.waiting().len(), 0, "the log shows it now");
        assert_eq!(outbox.logged(1).map(|sent| sent.key.as_str()), Some("k1"));
        outbox.accepted("k1", "tu_2".into(), true);
        let turn = outbox.get("k1").and_then(|sent| sent.turn.as_deref());
        assert_eq!(turn, Some("tu_2"), "its answer came after its event");
        assert_eq!(outbox.turn("k1").as_deref(), Some("tu_2"), "so it can change");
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
        outbox.push("k1".into(), "Go on".to_owned().into(), false);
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

    fn message(turn: &str, text: &str) -> QueuedMessage {
        QueuedMessage {
            turn: turn.into(),
            text: text.into(),
            held: false,
            held_by: None,
            error: None,
        }
    }

    fn waits(outbox: &Outbox) -> Vec<String> {
        outbox
            .waiting()
            .into_iter()
            .map(|message| message.text.to_string())
            .collect()
    }

    #[test]
    fn the_servers_list_has_the_word_on_what_waits() {
        let (a, b, c) = (message("tu_a", "One"), message("tu_b", "Two"), message("tu_c", "Two"));
        let mut outbox = Outbox::default();
        // Another app's, or this one's before a reload.
        outbox.queued(Some(std::slice::from_ref(&a)));
        assert_eq!(waits(&outbox), ["One"]);
        // Two with the same words: the list can say the first before its answer comes.
        outbox.push("k1".into(), "Two".to_owned().into(), true);
        outbox.push("k2".into(), "Two".to_owned().into(), true);
        outbox.queued(Some(&[a.clone(), b.clone()]));
        assert_eq!(waits(&outbox), ["One", "Two", "Two"]);
        outbox.accepted("k1", "tu_b".into(), true);
        // Or after it.
        outbox.accepted("k2", "tu_c".into(), true);
        assert_eq!(waits(&outbox), ["One", "Two", "Two"]);
        outbox.queued(Some(&[a.clone(), b.clone(), c.clone()]));
        assert_eq!(waits(&outbox), ["One", "Two", "Two"]);
        // Another app took one back.
        outbox.queued(Some(&[a, c]));
        assert_eq!(waits(&outbox), ["One", "Two"]);
    }

    #[test]
    fn a_message_taken_back_goes_at_once_and_comes_back_when_the_server_refuses() {
        let mut outbox = Outbox::default();
        outbox.queued(Some(&[message("tu_a", "One")]));
        assert_eq!(outbox.turn("tu_a").as_deref(), Some("tu_a"));
        outbox.take_back("tu_a", true);
        assert_eq!(waits(&outbox), Vec::<String>::new());
        outbox.take_back("tu_a", false);
        assert_eq!(waits(&outbox), ["One"]);
    }
}
