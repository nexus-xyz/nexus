//! The outbox: messages sent to a Code session, here or on another machine, by the id their sends carry
//! ([`crate::send_once::new_id`]). Most draw in the transcript until the log shows them (the app's `pending_sends.rs`).
//! A send to a machine that is asleep, starting or reconnecting waits for it (up to the wake's deadline), and the
//! composer is already empty: without the outbox the message would show nowhere meanwhile.
//!
//! The cloud sessions' model (`session_model.rs`) owns the outbox and is the only one that changes it. Each message
//! goes through two steps:
//! - [`Delivery::Sending`]: the session has not answered it. It shows, in order, until the session takes it
//!   (`CodeEvent::Sent`) or refuses it (`CodeEvent::Unsent`, which ends it here: in its open session it stays at the
//!   transcript's end with "Not sent", `held_back.rs`; elsewhere it goes back to the session's draft).
//!   [`Delivery::Stopped`] is the same once its cloud machine failed: the answer still comes, and the session no longer
//!   works for it.
//! - [`Delivery::Taken`]: its cloud machine took it, and the session works until its own state shows the message: a
//!   list read has the session, or the machine sleeps again. A message to this computer or a server leaves with its
//!   answer.
//!
//! An answer names its message's id, so it ends that message only, whatever else went to the session meanwhile: a
//! Continue button's send, or another window's.
//!
//! Where one shows is decided once, when it is sent ([`Outgoing::place_for`]), so it never moves while it waits
//! (design page "Cloud session: send into the transcript"):
//! - [`Place::Transcript`]: nothing runs and nothing else is on its way, so the message starts the next turn. It shows
//!   in the transcript at once, with one check: Nexus has it, the agent doesn't yet.
//! - [`Place::Queue`]: a turn runs or another message is ahead of it. It waits on the composer, "On queue", as a message
//!   sent during a turn does.
//!
//! The machine's log can show a message before the send is answered: while it wakes, the answer waits for the whole
//! wake. The row goes as soon as the log has the message ([`Outgoing::unseen`]), so it never shows twice. The log's
//! own message takes its place: at the transcript's end, or as the machine's queued row.
//!
//! Messages sent behind one on its way stay on this computer until nothing is on its way (`held_back.rs`).

use std::collections::HashMap;

use nexus_workbench::send_step::Step;

use crate::code::Block;

/// The messages sent to sessions that their own state does not show yet, in the order they went.
#[derive(Default)]
pub struct Outgoing {
    messages: Vec<Message>,
    /// What the message going out to each session waits on, as the workbench last told it (`wb:send_step`).
    steps: HashMap<String, Step>,
}

/// One message sent to a session.
#[derive(Debug, Clone)]
pub(crate) struct Message {
    /// The id its sends carry, which the machine's answer names.
    pub id: String,
    /// The id the message was sent with.
    pub session: String,
    /// The cloud machine the session runs on. None: this computer or a server.
    pub machine: Option<String>,
    pub text: String,
    /// The log's last message when this one went out. None: the log had not loaded, so nothing in it can be told
    /// from an older message with the same words.
    pub after: Option<i64>,
    pub place: Place,
    pub delivery: Delivery,
}

impl Message {
    /// Whether its session shows as working for it: on its way to a cloud machine, or taken there and not shown yet.
    fn delivering(&self) -> bool {
        self.machine.is_some() && self.delivery != Delivery::Stopped
    }
}

/// Where a message to a session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// On its way: the machine has not taken it. It may be waking or connecting.
    Sending,
    /// Its cloud machine failed or is gone. Its answer has not come yet, and it can only be a refusal.
    Stopped,
    /// The machine took it. The session's own state shows it once a list read has the session.
    Taken,
}

/// Where a message on its way shows until the log has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// At the transcript's end, with one check: it starts the next turn.
    Transcript,
    /// On the composer, "On queue": it waits behind a running turn or another message.
    Queue,
}

/// The person's messages in a session's log, with the event each one is: those in the transcript and those the agent
/// has not read.
fn logged(blocks: &[Block]) -> impl Iterator<Item = (i64, &str)> {
    blocks.iter().filter_map(|block| match block {
        Block::User {
            seq, text, from: None, ..
        }
        | Block::Queued { seq, text } => Some((*seq, text.as_str())),
        _ => None,
    })
}

/// The log's last message so far; None before the log has loaded.
pub fn last_logged(loaded: bool, blocks: &[Block]) -> Option<i64> {
    loaded.then(|| logged(blocks).map(|(seq, _)| seq).fold(-1, i64::max))
}

impl Outgoing {
    pub(crate) fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// The session took message `id`. One that makes its session work stays until the session's state shows it; any
    /// other leaves now. An answer to a message that never went through the outbox changes nothing.
    pub(crate) fn taken(&mut self, id: &str) {
        self.messages.retain_mut(|message| {
            if message.id != id {
                return true;
            }
            let works = message.delivering();
            message.delivery = Delivery::Taken;
            works
        });
    }

    /// The messages to a cloud machine that cannot take them (`can_arrive` returns false): one on its way waits for its
    /// answer without keeping its session working, and one taken leaves.
    pub(crate) fn stop(&mut self, can_arrive: impl Fn(&str) -> bool) {
        self.messages.retain_mut(|message| {
            if message.machine.as_deref().is_none_or(&can_arrive) {
                return true;
            }
            let waits = message.delivery != Delivery::Taken;
            message.delivery = Delivery::Stopped;
            waits
        });
    }

    /// Keep only the messages `keep` returns true for.
    pub(crate) fn retain(&mut self, keep: impl FnMut(&Message) -> bool) {
        self.messages.retain(keep);
        let messages = &self.messages;
        self.steps
            .retain(|session, _| messages.iter().any(|message| message.session == *session));
    }

    /// Where a message to `session` sent now shows: in the transcript when no turn runs (`running`) and no other
    /// message is on its way, else on the queue.
    pub fn place_for(&self, session: &str, running: bool) -> Place {
        if running || self.waiting(session).next().is_some() {
            Place::Queue
        } else {
            Place::Transcript
        }
    }

    /// Whether a message to cloud session `session` is on its way, or taken and not shown in its state yet: it works meanwhile.
    pub fn delivering(&self, session: &str) -> bool {
        self.messages
            .iter()
            .any(|message| message.session == session && message.delivering())
    }

    /// The message going out to `session` waits on `step`. Sends go out in order, so the step is the oldest's. A step
    /// for a session with nothing on its way here (another window's send) is dropped.
    pub(crate) fn step(&mut self, session: &str, step: Step) {
        if self.on_its_way(session).next().is_some() {
            self.steps.insert(session.to_string(), step);
        }
    }

    /// The send that was going out to `session` is over, so its step goes: sends to one session go out in order, and
    /// the next one has not waited on anything yet.
    pub(crate) fn step_over(&mut self, session: &str) {
        self.steps.remove(session);
    }

    /// What the message going out to `session` waits on, if the workbench said.
    pub fn step_of(&self, session: &str) -> Option<&Step> {
        self.steps.get(session)
    }

    /// Whether message `id` is on its way: sent, and not answered yet.
    pub fn waits(&self, id: &str) -> bool {
        self.messages
            .iter()
            .any(|message| message.id == id && message.delivery != Delivery::Taken)
    }

    /// The sessions of [`Self::delivering`], by the id each message was sent with.
    pub fn sessions(&self) -> impl Iterator<Item = &str> {
        self.messages
            .iter()
            .filter(|message| message.delivering())
            .map(|message| message.session.as_str())
    }

    fn on_its_way<'a>(&'a self, session: &str) -> impl Iterator<Item = &'a Message> {
        self.messages
            .iter()
            .filter(move |message| message.session == session && message.delivery != Delivery::Taken)
    }

    /// The messages still on their way to `session`, oldest first.
    pub fn waiting<'a>(&'a self, session: &str) -> impl Iterator<Item = &'a str> {
        self.on_its_way(session).map(|message| message.text.as_str())
    }

    /// Those of [`Self::waiting`] that `session`'s log does not show yet, each with where it shows. Each logged message
    /// stands for one sent.
    pub fn unseen(&self, session: &str, blocks: &[Block]) -> Vec<(&str, Place)> {
        let mut logged: Vec<(i64, &str)> = logged(blocks).collect();
        self.on_its_way(session)
            .filter(|message| {
                let seen = logged.iter().position(|(seq, text)| {
                    // One that waits on Gateway has no place in the log yet (`machines/core_queue.rs`).
                    let later = |after| *seq > after || crate::machines::waits_on_gateway(*seq);
                    message.after.is_some_and(later) && text.trim() == message.text.trim()
                });
                seen.map(|ix| logged.remove(ix)).is_none()
            })
            .map(|message| (message.text.as_str(), message.place))
            .collect()
    }

    /// Those of [`Self::unseen`] that show at `place`.
    pub fn unseen_at(&self, session: &str, blocks: &[Block], place: Place) -> Vec<&str> {
        self.unseen(session, blocks)
            .into_iter()
            .filter(|(_, at)| *at == place)
            .map(|(text, _)| text)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: Place = Place::Queue;

    fn sent(outgoing: &mut Outgoing, id: &str, text: &str, after: Option<i64>, place: Place) {
        outgoing.push(Message {
            id: id.into(),
            session: "s1".into(),
            machine: Some("cm_1".into()),
            text: text.into(),
            after,
            place,
            delivery: Delivery::Sending,
        });
    }

    #[test]
    fn a_step_lasts_until_its_message_is_answered() {
        let mut outgoing = Outgoing::default();
        outgoing.step("s1", Step::Stopping);
        assert_eq!(outgoing.step_of("s1"), None, "nothing of this window's is on its way");
        sent(&mut outgoing, "m_1", "first", None, Place::Transcript);
        sent(&mut outgoing, "m_2", "second", None, Q);
        outgoing.step("s1", Step::Stopping);
        assert_eq!(outgoing.step_of("s1"), Some(&Step::Stopping));
        outgoing.taken("m_1");
        outgoing.step_over("s1");
        assert_eq!(
            outgoing.step_of("s1"),
            None,
            "the next message has not waited on anything yet"
        );
    }

    /// The outbox keeps every send, but only one to a cloud machine makes its session work until a list shows it.
    #[test]
    fn a_message_to_this_computer_leaves_with_its_answer() {
        let mut outgoing = Outgoing::default();
        outgoing.push(Message {
            id: "m_1".into(),
            session: "s1".into(),
            machine: None,
            text: "first".into(),
            after: None,
            place: Place::Transcript,
            delivery: Delivery::Sending,
        });
        assert!(outgoing.waits("m_1"));
        assert!(!outgoing.delivering("s1"));
        assert_eq!(outgoing.sessions().count(), 0);
        outgoing.taken("m_1");
        assert!(!outgoing.waits("m_1"));
        assert!(outgoing.messages.is_empty());
    }

    fn user(seq: i64, text: &str) -> Block {
        Block::User {
            seq,
            at: 0,
            text: text.into(),
            from: None,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        }
    }

    /// Its number is below zero, so it says nothing of where the log ends.
    #[test]
    fn a_message_that_waits_on_gateway_shows_once() {
        let mut outgoing = Outgoing::default();
        let waits = |seq, text: &str| Block::Queued { seq, text: text.into() };
        let mut blocks = vec![user(4, "first"), waits(-1, "second")];
        assert_eq!(last_logged(true, &blocks), Some(4));
        assert_eq!(last_logged(true, &blocks[1..]), Some(-1));
        sent(&mut outgoing, "m_1", "third", last_logged(true, &blocks), Q);
        assert_eq!(outgoing.unseen("s1", &blocks).len(), 1);
        blocks.push(waits(-2, "third"));
        assert!(outgoing.unseen("s1", &blocks).is_empty());
    }

    #[test]
    fn a_message_the_log_shows_leaves_the_queue_once() {
        let mut outgoing = Outgoing::default();
        let mut blocks = vec![user(4, "continue")];
        sent(&mut outgoing, "m_1", "continue", last_logged(true, &blocks), Q);
        sent(&mut outgoing, "m_2", "continue", last_logged(true, &blocks), Q);
        assert_eq!(
            outgoing.unseen("s1", &blocks).len(),
            2,
            "an older message has the same words"
        );
        blocks.push(user(9, "continue"));
        assert_eq!(
            outgoing.unseen("s1", &blocks).len(),
            1,
            "one logged message is one sent"
        );
        blocks.push(Block::Queued {
            seq: 10,
            text: "continue".into(),
        });
        assert!(outgoing.unseen("s1", &blocks).is_empty());
        assert_eq!(
            outgoing.waiting("s1").count(),
            2,
            "the send's answer still ends each one"
        );
    }

    #[test]
    fn a_message_sent_before_the_log_loaded_stays() {
        let mut outgoing = Outgoing::default();
        sent(&mut outgoing, "m_1", "continue", last_logged(false, &[]), Q);
        assert_eq!(outgoing.unseen("s1", &[user(4, "continue")]), [("continue", Q)]);
    }

    /// The first message to an idle session starts its turn, so it shows in the transcript. One sent during a turn, or
    /// behind another message on its way, waits on the composer.
    #[test]
    fn only_a_message_that_starts_the_turn_shows_in_the_transcript() {
        let mut outgoing = Outgoing::default();
        assert_eq!(outgoing.place_for("s1", false), Place::Transcript);
        assert_eq!(outgoing.place_for("s1", true), Q, "a turn runs");
        sent(&mut outgoing, "m_1", "first", None, Place::Transcript);
        assert_eq!(outgoing.place_for("s1", false), Q, "another is ahead of it");
        assert_eq!(
            outgoing.place_for("s2", false),
            Place::Transcript,
            "each session on its own"
        );
        sent(&mut outgoing, "m_2", "second", None, Q);
        assert_eq!(outgoing.unseen_at("s1", &[], Place::Transcript), ["first"]);
        assert_eq!(outgoing.unseen_at("s1", &[], Q), ["second"]);
        // Its place stays once sent: the first taken, the second still waits on the composer.
        outgoing.taken("m_1");
        assert!(outgoing.unseen_at("s1", &[], Place::Transcript).is_empty());
        assert_eq!(outgoing.unseen_at("s1", &[], Q), ["second"]);
    }
}
