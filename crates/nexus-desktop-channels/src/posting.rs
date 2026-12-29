//! A send adds a row synchronously. The POST and the live feed can confirm it
//! in either order. Neither path writes to the composer after submission.
use super::outbox::{Delivery, Outbox, Outgoing};
use super::*;
use nexus_board_client::{Error, NewMessage};

// Leading whitespace can turn an @nexus request into a Markdown code sample.
// The preview, the session check and the server must see the same prose.
fn post_text(text: &str, has_files: bool) -> Option<&str> {
    let text = text.trim_end();
    (has_files || !text.is_empty()).then_some(text)
}

fn failure(error: Error) -> &'static str {
    match error {
        Error::Transport(_) => "Couldn’t confirm delivery. Check your connection.",
        Error::Unauthorized(_) => "Message not sent. Check your sign-in.",
        Error::Forbidden(_) => "You don’t have permission to post here.",
        Error::NotFound(_) => "This conversation or file is unavailable.",
        Error::Api(e) if e.status == 429 => "Message not sent. Try again in a moment.",
        _ => "Message not sent",
    }
}

/// One confirmation at a time. Replacing it also cancels the old timer.
pub(super) struct Sent {
    pub id: String,
    pub fading: bool,
    _timer: Task<()>,
}

impl Channels {
    fn confirm_sent(&mut self, saved: &Message, cx: &mut Context<Self>) {
        if saved.deleted {
            return;
        }
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1400))
                .await;
            if this
                .update(cx, |this, cx| {
                    if let Some(sent) = &mut this.sent {
                        sent.fading = true;
                    }
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Channels closed before the sent label faded");
                return;
            }
            cx.background_executor().timer(crate::motion::UI).await;
            if this
                .update(cx, |this, cx| {
                    this.sent = None;
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Channels closed while the sent label faded");
            }
        });
        self.sent = Some(Sent {
            id: saved.id.clone(),
            fading: false,
            _timer: timer,
        });
    }

    pub(super) fn local_posts(&self, pane: Pane) -> &[Outgoing] {
        if pane == Pane::Thread && self.destination.root.is_none() {
            return &[];
        }
        self.outbox.at(&self.target(pane))
    }

    // Board history occupies the front of the virtual list. Each outbox
    // transition updates only the local rows of the affected conversation.
    fn edit_outbox<T>(&mut self, to: &Destination, change: impl FnOnce(&mut Outbox) -> T) -> T {
        let before = self.outbox.at(to).len();
        let result = change(&mut self.outbox);
        let after = self.outbox.at(to).len();
        let pane = if to.root.is_some() { Pane::Thread } else { Pane::Channel };
        if (before != 0 || after != 0) && self.target(pane) == *to {
            let (list, saved) = match pane {
                Pane::Channel => (&self.timeline, self.roots.len()),
                Pane::Thread => (&self.replies, self.thread.len()),
            };
            if before != after {
                list.splice(saved..saved + before, after);
            } else {
                list.remeasure_items(saved..saved + after);
            }
        }
        result
    }

    pub(super) fn acknowledge_outbox(&mut self, roots: &[ThreadSummary], replies: &[Message], cx: &mut Context<Self>) {
        let channel = self.target(Pane::Channel);
        let mut saved = self.edit_outbox(&channel, |posts| {
            posts.acknowledge(&channel, roots.iter().map(|r| &r.message))
        });
        if self.destination.root.is_some() {
            let thread = self.target(Pane::Thread);
            saved = self
                .edit_outbox(&thread, |posts| posts.acknowledge(&thread, replies.iter()))
                .or(saved);
        }
        if let Some(saved) = saved {
            self.confirm_sent(saved, cx);
        }
    }

    pub(super) fn post(&mut self, pane: Pane, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = post_text(text, !self.pane(pane).editor.draft.files.is_empty()) else {
            return;
        };
        let Some(board) = self.board() else { return };
        let tagged = sessions::tagged(text);
        if tagged && self.checking_plan() {
            cx.notify();
            return;
        }
        let plan = self
            .sessions
            .target
            .agent
            .filter(|_| tagged && self.can_request_turn(pane));
        if let Some(reason) = self.post_blocked(pane, plan) {
            self.pane_mut(pane).editor.problem = Some(reason.into());
            cx.notify();
            return;
        }
        let Some(session) = self.session.as_ref() else { return };
        let to = self.target(pane);
        let actor = session.actor.clone();
        let field = self.pane_mut(pane);
        let draft = std::mem::take(&mut field.editor).draft;
        let choice = plan.and(draft.choice);
        let files = draft.files;
        field.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.deleting = None;
        let mut post = Outgoing::new(&to, &actor, text.to_owned(), files, plan);
        post.choice = choice.clone();
        let request = post.request();
        self.edit_outbox(&to, |posts| posts.push(to.clone(), post));
        match pane {
            Pane::Channel => self.timeline.set_follow_mode(FollowMode::Tail),
            Pane::Thread => self.replies.set_follow_mode(FollowMode::Tail),
        }
        self.reconcile_activity(cx);
        self.dispatch_post(board, pane, request, plan.map(|agent| (agent, choice)), window, cx);
    }

    pub(super) fn checking_plan(&self) -> bool {
        self.sessions.checking && self.public_channel() && !self.sessions.target.enabled
    }

    pub(super) fn post_blocked(
        &self,
        pane: Pane,
        plan: Option<nexus_board_client::ThreadAgent>,
    ) -> Option<&'static str> {
        if self.writing.is_some() {
            Some("Wait for the current change to finish.")
        } else if plan.is_some() && self.turn_pending(pane) {
            Some("Wait for Nexus to acknowledge the previous request.")
        } else if plan.is_some() && !self.can_request_turn(pane) {
            Some("Nexus requests are unavailable in this conversation.")
        } else if plan.is_some() && plan != self.sessions.target.agent {
            Some("The provider changed. Review the new plan before sending a new request.")
        } else {
            None
        }
    }

    pub(super) fn retry_post(&mut self, pane: Pane, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_send(pane, cx) {
            return;
        }
        let Some(board) = self.board() else { return };
        let to = self.target(pane);
        let Some(post) = self.local_posts(pane).iter().find(|post| post.message.id == id) else {
            return;
        };
        if self.post_blocked(pane, post.plan).is_some() {
            return;
        }
        let plan = post.plan;
        let choice = post.choice.clone();
        let Some(request) = self.edit_outbox(&to, |posts| posts.retry(&to, id).map(Outgoing::request)) else {
            return;
        };
        self.dispatch_post(board, pane, request, plan.map(|agent| (agent, choice)), window, cx);
    }

    pub(super) fn discard_post(&mut self, pane: Pane, id: &str, cx: &mut Context<Self>) {
        if self
            .local_posts(pane)
            .iter()
            .any(|p| p.message.id == id && matches!(p.delivery, Delivery::Failed(_)))
        {
            let to = self.target(pane);
            self.edit_outbox(&to, |posts| posts.remove(&to, id));
            cx.notify();
        }
    }

    fn dispatch_post(
        &mut self,
        board: Board,
        pane: Pane,
        request: NewMessage,
        plan: Option<(
            nexus_board_client::ThreadAgent,
            Option<nexus_board_client::ThreadChoice>,
        )>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = self.target(pane);
        let id = request.id.clone().expect("outgoing messages have a retry key");
        let tagged = plan.is_some();
        let job = start(async move { board.post(&request).await });
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = job
                .await
                .map_err(|_| "Message not sent")
                .and_then(|post| post.map_err(failure));
            if this
                .update_in(cx, |this, window, cx| {
                    if tagged {
                        this.writing = None;
                    }
                    match result {
                        Ok(saved) => {
                            // A snapshot can confirm, update or remove this post before
                            // the POST returns. Never reinsert the earlier version.
                            let pending = this.edit_outbox(&to, |posts| posts.remove(&to, &id));
                            if pending && this.connected() {
                                this.activity
                                    .note(&saved, this.session.as_ref().map(|s| s.actor.as_str()), false);
                                this.reconcile_activity(cx);
                                if this.target(pane) == to {
                                    this.show_saved(&saved, pane);
                                    this.confirm_sent(&saved, cx);
                                    if this.visible(cx) {
                                        this.prepare_images(cx);
                                    }
                                }
                            }
                            if let Some((agent, choice)) = plan {
                                this.tagged_post(&saved, agent, choice, window, cx);
                            }
                            if (pending || tagged) && this.destination.path == to.path {
                                this.refresh(window, cx);
                            }
                        }
                        Err(reason) => {
                            // A lost HTTP response can follow a successful live echo.
                            this.edit_outbox(&to, |posts| posts.fail(&to, &id, reason));
                        }
                    }
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Board closed during a post");
            }
        });
        // A tagged request may open a thread and use the sender's plan. Keep its existing
        // write guard until the server confirms it. Ordinary sends can overlap.
        if tagged {
            self.writing = Some(task);
        } else {
            task.detach();
        }
        cx.notify();
    }

    // Keep the canonical row visible through the refresh, even if that read
    // fails. A live snapshot may already have a newer version of this message.
    fn show_saved(&mut self, saved: &Message, pane: Pane) {
        match pane {
            Pane::Channel if !self.roots.iter().any(|r| r.message.id == saved.id) => {
                let end = self.roots.len();
                self.roots.push(ThreadSummary {
                    message: saved.clone(),
                    replies: 0,
                    last: None,
                });
                self.timeline.splice(end..end, 1);
            }
            Pane::Thread if !self.thread.iter().any(|m| m.id == saved.id) => {
                let end = self.thread.len();
                self.thread.push(saved.clone());
                self.replies.splice(end..end, 1);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Channels, Destination, Outgoing, post_text, sessions};
    use gpui_kit::{Modifiers, TestAppContext, px, size};

    #[test]
    fn sending_a_code_example_keeps_its_indentation_and_never_requests_a_turn() {
        for example in [
            "    @nexus only an example",
            "\t@nexus do not send",
            "\n    @nexus sample",
        ] {
            let text = post_text(example, false).expect("draft containing a code example");
            assert_eq!(text, example);
            assert!(!sessions::tagged(text));
        }
    }

    #[test]
    fn blank_text_is_only_sent_with_a_file() {
        assert_eq!(post_text("\n  ", false), None);
        assert_eq!(post_text("\n  ", true), Some(""));
    }

    #[gpui_kit::test]
    fn a_failed_post_stays_in_its_channel_until_discarded(cx: &mut TestAppContext) {
        super::super::init_test_window(cx);
        let (view, cx) = cx.add_window_view(|w, cx| Channels::new(None, w, cx));
        cx.simulate_resize(size(px(660.), px(700.)));
        let channel = Destination {
            path: Some("general".into()),
            root: None,
        };
        let post = Outgoing::new(&channel, "me", "First post".into(), vec![], None);
        let id = post.message.id.clone();
        view.update_in(cx, |v, w, cx| {
            v.select(channel.clone(), w, cx);
            v.edit_outbox(&channel, |posts| posts.push(channel.clone(), post));
            v.channel_box.input.update(cx, |s, cx| s.set_value("Next draft", w, cx));
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("board-sending").is_some());
        assert!(cx.debug_bounds("board-open-thread").is_none());
        assert!(cx.debug_bounds("board-retry-post").is_none());
        view.update_in(cx, |v, w, cx| {
            v.select(
                Destination {
                    path: Some("another".into()),
                    root: None,
                },
                w,
                cx,
            );
            v.edit_outbox(&channel, |posts| posts.fail(&channel, &id, "Message not sent"));
            assert_eq!(v.timeline.item_count(), 0);
            v.select(channel.clone(), w, cx);
            assert_eq!(v.timeline.item_count(), 1);
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("board-retry-post").is_some());
        let discard = cx.debug_bounds("board-discard-post").expect("discard button");
        cx.simulate_click(discard.center(), Modifiers::none());
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            assert_eq!(v.timeline.item_count(), 0);
            assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Next draft");
        });
    }
}
