//! Local messages follow their destination. Keep them out of server history:
//! they have no Board ID for actions, thread sessions, or assistant context.
use super::Destination;
use nexus_board_client::{Attachment, Author, Message, NewMessage, ThreadAgent};
use std::collections::HashMap;

// Board returns a new message ID, not the request's idempotency key. The label
// lets a live snapshot identify our post even if Board resolved @mentions.
const CLIENT_ID: &str = "nexus.client-id";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Delivery {
    Sending,
    Failed(&'static str),
}

pub(super) struct Outgoing {
    pub message: Message,
    pub delivery: Delivery,
    /// The plan disclosed at Send, kept through an offline retry. None means message only.
    pub plan: Option<ThreadAgent>,
    pub choice: Option<nexus_board_client::ThreadChoice>,
}

impl Outgoing {
    pub fn new(to: &Destination, actor: &str, text: String, files: Vec<Attachment>, plan: Option<ThreadAgent>) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        let message = Message {
            id,
            channel: to.path.clone().expect("a post has a channel"),
            re: to.root.clone(),
            reply_to: None,
            text,
            attachments: files,
            by: Author {
                actor: actor.into(),
                principal: actor.into(),
                profile: None,
            },
            author: None,
            created_at: chrono::Utc::now().to_rfc3339(),
            labels: Default::default(),
            reactions: Default::default(),
            edited_at: None,
            deleted: false,
            version: 0,
            revision: 0,
        };
        Self {
            message,
            delivery: Delivery::Sending,
            plan,
            choice: None,
        }
    }

    /// Derive every attempt from the immutable local copy, never from the next draft.
    pub fn request(&self) -> NewMessage {
        let m = &self.message;
        let mut post = match &m.re {
            Some(root) => NewMessage::reply(root, &m.text),
            None => NewMessage::post(&m.channel, &m.text),
        };
        post.id = Some(m.id.clone());
        post.labels.insert(CLIENT_ID.into(), m.id.clone());
        post.attachments = m.attachments.iter().map(|file| file.id.clone()).collect();
        post
    }

    fn matches(&self, saved: &Message) -> bool {
        let local = &self.message;
        saved.labels.get(CLIENT_ID) == Some(&local.id)
            && saved.by.actor == local.by.actor
            && saved.channel == local.channel
            && saved.re == local.re
    }
}

#[derive(Default)]
pub(super) struct Outbox {
    rows: HashMap<Destination, Vec<Outgoing>>,
}

impl Outbox {
    pub fn at(&self, to: &Destination) -> &[Outgoing] {
        self.rows.get(to).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn push(&mut self, to: Destination, post: Outgoing) {
        self.rows.entry(to).or_default().push(post);
    }

    pub fn retry(&mut self, to: &Destination, id: &str) -> Option<&Outgoing> {
        let post = self.rows.get_mut(to)?.iter_mut().find(|p| p.message.id == id)?;
        if !matches!(post.delivery, Delivery::Failed(_)) {
            return None;
        }
        post.delivery = Delivery::Sending;
        Some(post)
    }

    pub fn fail(&mut self, to: &Destination, id: &str, reason: &'static str) {
        if let Some(post) = self
            .rows
            .get_mut(to)
            .and_then(|rows| rows.iter_mut().find(|p| p.message.id == id))
        {
            post.delivery = Delivery::Failed(reason);
        }
    }

    pub fn remove(&mut self, to: &Destination, id: &str) -> bool {
        self.retain(to, |post| post.message.id != id)
    }

    pub fn acknowledge<'a>(
        &mut self,
        to: &Destination,
        messages: impl Iterator<Item = &'a Message> + Clone,
    ) -> Option<&'a Message> {
        let mut latest = None;
        self.retain(to, |post| {
            if let Some(saved) = messages.clone().find(|saved| post.matches(saved)) {
                latest = Some(saved);
                return false;
            }
            true
        });
        latest
    }

    fn retain(&mut self, to: &Destination, keep: impl FnMut(&Outgoing) -> bool) -> bool {
        let Some(rows) = self.rows.get_mut(to) else {
            return false;
        };
        let before = rows.len();
        rows.retain(keep);
        let changed = rows.len() != before;
        if rows.is_empty() {
            self.rows.remove(to);
        }
        changed
    }
}

#[cfg(test)]
#[path = "outbox_tests.rs"]
mod tests;
