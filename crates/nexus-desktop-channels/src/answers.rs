//! Only the starter may deliver a cloud answer. Everyone reads the resulting Board reply
//! through the ordinary feed. A retry here can never repeat a prompt.
use super::*;
use nexus_board_client::{AnswerStatus, Error, ThreadSession};
use std::time::Duration;

const RETRY: &str = "Couldn’t load the answer. Retry to check again without resending.";
const OFF: &str = "Cloud history is off. Nexus can’t load this answer.";
const BLOCKED: &str = "Check your sign-in and access to this thread to load the answer.";

impl Channels {
    pub(super) fn follow_answers(&mut self, root: &str, cx: &mut Context<Self>) {
        let Some(link) = self.sessions.links.get(root) else {
            return;
        };
        let Some(id) = link.id.clone() else { return };
        if !link.pending
            || self.sessions.target.sample
            || self.sessions.following.contains_key(root)
            || !self.connected()
            || !self.sessions.target.enabled
        {
            return;
        }
        self.sessions.answer_error.remove(root);
        let root = root.to_owned();
        let key = root.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut failures = 0;
            let mut waits = 0;
            let reason = loop {
                // Drop the credential between calls. A tab change doesn't stop a reply,
                // but a sign-out, new session or organization change must.
                let Ok(Some(board)) = this.read_with(cx, |v, _| {
                    if !v.waiting_for(&root, &id) {
                        return None;
                    }
                    v.board()
                }) else {
                    break None;
                };
                let at = root.clone();
                let result = start(async move { board.thread_answers(&at).await }).await;
                let delay = match result {
                    Ok(Ok(answer)) if answer.session.root == root && answer.session.id.as_deref() == Some(&id) => {
                        let status = answer.status;
                        let pending = answer.session.pending;
                        let accepted = this.update(cx, |view, cx| {
                            if !view.waiting_for(&root, &id) {
                                return false;
                            }
                            view.accept_answer(&root, answer.session, cx);
                            true
                        });
                        if !matches!(accepted, Ok(true)) {
                            break None;
                        }
                        failures = 0;
                        match status {
                            AnswerStatus::Disabled => break Some(OFF),
                            _ if !pending => break None,
                            AnswerStatus::More | AnswerStatus::Ready => 0,
                            AnswerStatus::Waiting => {
                                waits += 1;
                                if waits >= 360 {
                                    break Some(RETRY);
                                }
                                if waits < 20 { 2 } else { 5 }
                            }
                        }
                    }
                    Ok(Ok(_)) | Ok(Err(Error::Unauthorized(_) | Error::Forbidden(_) | Error::NotFound(_))) => {
                        break Some(BLOCKED);
                    }
                    _ => {
                        failures += 1;
                        if failures >= 4 {
                            break Some(RETRY);
                        }
                        1 << failures
                    }
                };
                if delay > 0 {
                    let wait = crate::platform::pace(Duration::from_secs(delay), cx);
                    cx.background_executor().timer(wait).await;
                }
            };
            let _ = this.update(cx, |v, cx| {
                v.sessions.following.remove(&root);
                if let Some(note) = reason
                    && v.waiting_for(&root, &id)
                    && v.connected()
                {
                    v.sessions.answer_error.insert(root, note);
                }
                cx.notify();
            });
        });
        self.sessions.following.insert(key, task);
        cx.notify();
    }

    fn waiting_for(&self, root: &str, id: &str) -> bool {
        self.sessions.target.enabled
            && self
                .sessions
                .links
                .get(root)
                .is_some_and(|link| link.pending && link.id.as_deref() == Some(id))
    }

    fn accept_answer(&mut self, root: &str, session: ThreadSession, cx: &mut Context<Self>) {
        if self.sessions.links.get(root) != Some(&session) {
            self.sessions.links.insert(root.to_owned(), session);
            if self.destination.root.as_deref() == Some(root) {
                cx.notify();
            }
        }
    }
}
