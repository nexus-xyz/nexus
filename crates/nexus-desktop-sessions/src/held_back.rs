//! Messages to a cloud session held on this computer behind one on its way (`outgoing.rs`). Each is a waiting message
//! (`cloud/waiting.rs`) the person can rewrite, take back or send now. The next goes once nothing is on its way
//! ([`HeldBack::next`]). A message whose files go in pieces is not held: it goes at once.
//!
//! The messages a session's machine refused are here too ([`Refused`]): each stays at the transcript's end with "Not
//! sent", Try again and Edit.
//!
//! No machine has any of them, so the cloud sessions' model does not hold them: they are the person's to change.

use std::collections::HashMap;

use crate::attachments::Draft;
use crate::cloud::waiting::{self, Push, Waiting};

/// The messages held here, by session.
#[derive(Default)]
pub struct HeldBack {
    by_session: HashMap<String, Waiting>,
    /// The messages the machine refused, by session, oldest first, until Try again or Edit takes each
    /// ([`HeldBack::take_refused`]).
    refused: HashMap<String, Vec<Refused>>,
}

/// A message the session's machine refused (`CodeEvent::Unsent`), with all it held and why.
pub struct Refused {
    pub text: String,
    pub attachments: Draft,
    pub error: String,
}

impl HeldBack {
    /// Whether messages to `session` wait here already.
    pub fn holds(&self, session: &str) -> bool {
        self.by_session
            .get(session)
            .is_some_and(|held| !held.messages().is_empty())
    }

    /// The sessions with messages held here.
    pub fn sessions(&self) -> Vec<String> {
        self.by_session
            .iter()
            .filter(|(_, held)| !held.messages().is_empty())
            .map(|(session, _)| session.clone())
            .collect()
    }

    /// The messages to `session` held here.
    pub fn held(&self, session: &str) -> Option<&Waiting> {
        self.by_session.get(session)
    }

    /// Keep `message` to `session` here, behind the others. A full queue gives it back.
    pub fn hold_back(&mut self, session: &str, message: waiting::Message) -> Push {
        self.by_session.entry(session.to_string()).or_default().push(message)
    }

    /// [`HeldBack::hold_back`] for a message that went out before, or was about to: it keeps the id its sends carried,
    /// so a host that keeps message ids tells the agent once.
    pub fn hold_back_sent(&mut self, session: &str, message: waiting::Message) -> Push {
        let id = (!message.send_id.is_empty()).then(|| message.send_id.clone());
        self.by_session
            .entry(session.to_string())
            .or_default()
            .push_as(message, id)
    }

    /// The next held message to send to `session`, taken off its queue. None while one is `on_its_way`, while the next
    /// is being rewritten, or when none waits.
    pub fn next(&mut self, session: &str, on_its_way: bool) -> Option<waiting::Message> {
        if on_its_way {
            return None;
        }
        let held = self.by_session.get(session)?;
        if held.holds() {
            return None;
        }
        // An empty queue is dropped before `next` would close it: the next message behind one on its way opens another.
        if held.messages().is_empty() {
            self.by_session.remove(session);
            return None;
        }
        let next = held.next();
        // It goes now, as any message: it no longer waits here.
        held.answered();
        next
    }

    /// The machine refused `message` to `session`: it stays in the transcript until sent again or edited.
    pub fn refuse(&mut self, session: &str, message: Refused) {
        self.refused.entry(session.to_string()).or_default().push(message);
    }

    /// The messages to `session` its machine refused, oldest first.
    pub fn refused(&self, session: &str) -> &[Refused] {
        self.refused.get(session).map(Vec::as_slice).unwrap_or_default()
    }

    /// Takes refused message `ix` of `session` back, for Try again or Edit.
    pub fn take_refused(&mut self, session: &str, ix: usize) -> Option<Refused> {
        let refused = self.refused.get_mut(session)?;
        let message = (ix < refused.len()).then(|| refused.remove(ix));
        if refused.is_empty() {
            self.refused.remove(session);
        }
        message
    }

    /// `session` is gone: nothing waits for it here.
    pub fn forget(&mut self, session: &str) {
        self.refused.remove(session);
        if let Some(held) = self.by_session.remove(session) {
            held.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(text: &str) -> waiting::Message {
        waiting::Message {
            text: text.into(),
            ..waiting::Message::default()
        }
    }

    /// A refused message stays, by session and in order, until Try again or Edit takes it, or the session goes.
    #[test]
    fn a_refused_message_stays_until_taken() {
        let mut held_back = HeldBack::default();
        for text in ["first", "second"] {
            let refused = Refused {
                text: text.into(),
                attachments: Draft::default(),
                error: "No session s1.".into(),
            };
            held_back.refuse("s1", refused);
        }
        let texts = |held_back: &HeldBack| -> Vec<String> {
            held_back
                .refused("s1")
                .iter()
                .map(|message| message.text.clone())
                .collect()
        };
        assert_eq!(texts(&held_back), ["first", "second"]);
        assert!(held_back.refused("s2").is_empty(), "each session on its own");
        assert!(held_back.take_refused("s1", 2).is_none());
        assert_eq!(
            held_back.take_refused("s1", 1).map(|message| message.text).as_deref(),
            Some("second")
        );
        assert_eq!(texts(&held_back), ["first"]);
        held_back.forget("s1");
        assert!(held_back.refused("s1").is_empty());
    }

    /// Messages held here go one at a time, in order, once nothing is on its way. One being rewritten holds those
    /// after it.
    #[test]
    fn held_messages_go_in_order_once_nothing_is_on_its_way() {
        let mut held_back = HeldBack::default();
        assert!(!held_back.holds("s1"));
        for text in ["second", "third"] {
            assert!(matches!(held_back.hold_back("s1", held(text)), Push::Queued));
        }
        assert!(held_back.holds("s1"));
        assert!(held_back.next("s1", true).is_none(), "first is on its way");
        let ids: Vec<u64> = held_back
            .held("s1")
            .expect("held")
            .texts()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let (hold, _) = waiting::Hold::new(held_back.held("s1").cloned().expect("held"), ids[0]).expect("second waits");
        assert!(held_back.next("s1", false).is_none(), "second is being rewritten");
        assert!(hold.save("second, rewritten".into(), Default::default()));
        let next = held_back.next("s1", false).expect("second goes");
        assert_eq!(next.text, "second, rewritten");
        assert!(held_back.next("s1", true).is_none(), "second is on its way");
        assert_eq!(
            held_back.next("s1", false).map(|message| message.text).as_deref(),
            Some("third")
        );
        assert!(held_back.next("s1", false).is_none());
        assert!(held_back.held("s1").is_none(), "an empty queue is dropped");
        // A queue dropped empty opens again for the next message behind one on its way.
        assert!(matches!(held_back.hold_back("s1", held("fifth")), Push::Queued));
        held_back.forget("s1");
        assert!(held_back.held("s1").is_none());
    }
}
