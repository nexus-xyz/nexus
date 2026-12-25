//! The messages that wait for their turn: `changeQueuedMessage`, `interruptSession`, and what starts next.

use nexus_protocol::args::{ChangeQueuedMessageArgs, QueueChange, SessionCommandArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::session::HeldBy;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::engine::Session;
use crate::{FakeServer, Follows};

/// A message that waits for its turn, by the turn's id.
#[derive(Debug, Clone)]
pub(crate) struct Message {
    pub(crate) id: String,
    pub(crate) text: String,
    /// A person holds this one.
    pub(crate) by_person: bool,
    /// The turn before it was stopped or failed.
    pub(crate) by_end: bool,
}

impl Message {
    /// It waits until a person lets it go.
    pub(crate) fn held(&self) -> bool {
        self.by_person || self.by_end
    }

    pub(crate) fn held_by(&self) -> Option<HeldBy> {
        match (self.by_person, self.by_end) {
            (true, _) => Some(HeldBy::Person),
            (false, true) => Some(HeldBy::Engine),
            (false, false) => None,
        }
    }
}

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

impl Session {
    /// A person goes on: what a stopped or failed turn held waits no more.
    pub(crate) fn go_on(&mut self) {
        for message in &mut self.queue {
            message.by_end = false;
        }
    }
}

impl FakeServer {
    pub(crate) fn change_queued(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: ChangeQueuedMessageArgs = parse(args)?;
        if let QueueChange::Edit { attachments, .. } = &args.change
            && let Some(unknown) = attachments.iter().find(|id| !self.attachments.contains(*id))
        {
            return Err(refused("attachments", &format!("The session has no upload {unknown}.")));
        }
        let session = self.session_mut(&args.session)?;
        let at = session.queue.iter().position(|message| message.id == args.message);
        let at = at.ok_or_else(|| refused("message", "This message does not wait in the queue any more."))?;
        let mut effect = Effect::RunQueue(args.session.clone());
        match args.change {
            QueueChange::Edit { text, .. } => session.queue[at].text = text,
            QueueChange::Hold { held } => session.queue[at].by_person = held,
            QueueChange::Move { position: 0 } => return Err(refused("change", "A place in the queue starts at 1.")),
            QueueChange::Move { position } => {
                let message = session.queue.remove(at);
                let to = (position as usize - 1).min(session.queue.len());
                session.queue.insert(to, message);
            }
            QueueChange::SendNow => {
                let mut message = session.queue.remove(at);
                message.by_person = false;
                session.queue.insert(0, message);
                session.go_on();
                session.now = session.running.is_some();
                if session.now {
                    effect = Effect::Interrupt(args.session);
                }
            }
            QueueChange::Cancel => {
                let id = session.queue.remove(at).id;
                session
                    .turns
                    .insert(id.clone(), json!({"id": id, "state": "interrupted"}));
            }
        }
        after.push(effect);
        Ok(json!({}))
    }

    pub(crate) fn stop_turn(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: SessionCommandArgs = parse(args)?;
        self.session(&args.session)?;
        after.push(Effect::Interrupt(args.session));
        Ok(json!({}))
    }

    /// A turn ended. One that was stopped or failed holds what waits: the person reads it first.
    pub(crate) fn hold_queue(&mut self, id: &str, status: &str) {
        let Ok(session) = self.session_mut(id) else { return };
        let now = std::mem::take(&mut session.now);
        if now || status == "completed" {
            return;
        }
        for message in &mut session.queue {
            message.by_end = true;
        }
    }

    /// Stops the turn that runs. What its answer said so far stays.
    pub(crate) fn interrupt(&mut self, id: &str) {
        let Ok(session) = self.session(id) else { return };
        let Some(turn) = session.running.clone() else { return };
        for partial in session.partials.clone() {
            let kind = partial.kind.as_deref().unwrap_or("text");
            let event = json!({"kind": kind, "id": partial.id, "text": partial.text, "parent": null});
            let _ = self.store(id, event, Some(turn.clone()));
        }
        let event = json!({
            "kind": "turnEnd", "turnId": turn, "status": "interrupted", "costUsd": null, "durationMs": 0, "error": null,
        });
        let _ = self.store(id, event, Some(turn));
    }

    /// Sends each watch on a session the messages that wait, when they changed since it last said them.
    pub(crate) fn send_queues(&mut self) {
        let mut changed = Vec::new();
        for (sub, watch) in &mut self.watches {
            if let Follows::Events { queue: said, .. } = &mut watch.follows
                && let Some(session) = self.sessions.get(&watch.session)
                && *said != session.queue()
            {
                *said = session.queue();
                changed.push((*sub, json!({"session": watch.session, "queue": session.queue()})));
            }
        }
        for (sub, payload) in changed {
            self.send_to(sub, "sessionQueue", payload, None);
        }
    }

    /// Starts the first message that waits and is not held, when no turn runs.
    pub(crate) fn run_queue(&mut self, id: &str) {
        let Ok(session) = self.session_mut(id) else { return };
        if session.running.is_some() || session.offline() {
            return;
        }
        let Some(at) = session.queue.iter().position(|message| !message.held()) else {
            return;
        };
        let next = session.queue.remove(at);
        let _ = self.store(id, json!({"kind": "user", "text": next.text}), None);
        let start = json!({"kind": "turnStart", "turnId": next.id});
        let _ = self.store(id, start, Some(next.id));
    }
}
