//! Rewind and Edit on a person's side message, as on a session's (`code_view.rs`, `user-message.tsx`). Rewind goes back
//! to before the message and puts it in the composer; Edit rewrites it in place and sends it in its stead. The later
//! messages stay, dimmed; files stay as they are. Both ask the engine (`wb_rewind_message`), so a side chat on a
//! server takes them too.
use super::*;
use crate::attachments::Draft;
use crate::workspace::code_view::{EditCall, edit_calls, restored_draft};
use crate::workspace::message_editor::{self, EditAttachments};
use nexus_workbench::event::Image;

/// Rewind's confirmation under message `seq`.
pub(super) struct Rewinding {
    pub(super) seq: i64,
    pub(super) busy: bool,
    pub(super) error: Option<String>,
}

/// Message `seq` rewritten in place.
pub(super) struct Editing {
    pub(super) seq: i64,
    pub(super) input: Entity<TextareaState>,
    /// The message's images, then what the person adds or removes while editing.
    pub(super) attachments: EditAttachments,
    pub(super) busy: bool,
    pub(super) error: Option<String>,
    _subscription: Subscription,
}

impl Editing {
    /// Whether Send may go: some text or an attachment, every attach read, no send under way.
    pub(super) fn sendable(&self, cx: &App) -> bool {
        let held = &self.attachments;
        message_editor::can_send(&self.input.read(cx).value(), held.count(), held.attaching, self.busy)
    }
}

/// Where the side chat holds the attachments of the message being edited ([`message_editor::Slot`]).
pub(super) fn edit_attachments(this: &mut SideChat) -> Option<&mut EditAttachments> {
    this.editing.as_mut().map(|editing| &mut editing.attachments)
}

impl SideChat {
    /// Whether a message takes Rewind and Edit: the person's own, still in the conversation, while the side chat is
    /// reachable (`can_act_on`). While the agent runs they show, but disabled.
    pub(super) fn can_edit(&self, linked: bool, rewound: bool) -> bool {
        self.can_compose() && !linked && !rewound
    }

    fn user_message(&self, seq: i64) -> Option<(String, Vec<Image>)> {
        self.blocks.iter().find_map(|block| match block.inner() {
            Block::User {
                seq: at,
                text,
                image_data,
                ..
            } if *at == seq => Some((text.clone(), image_data.clone())),
            _ => None,
        })
    }

    pub(super) fn ask_rewind(&mut self, seq: i64, cx: &mut Context<Self>) {
        if self.summary.status.busy() {
            return;
        }
        self.editing = None;
        self.rewinding = Some(Rewinding {
            seq,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn cancel_rewind(&mut self, cx: &mut Context<Self>) {
        if !self.rewinding.as_ref().is_some_and(|rewinding| rewinding.busy) {
            self.rewinding = None;
            cx.notify();
        }
    }

    /// Rewind to before the message being confirmed: the message goes back to the composer, under what is typed.
    pub(super) fn confirm_rewind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(seq) = self.rewinding.as_ref().filter(|r| !r.busy).map(|r| r.seq) else {
            return;
        };
        let Some((text, images)) = self.user_message(seq) else {
            return;
        };
        if let Some(rewinding) = &mut self.rewinding {
            rewinding.busy = true;
            rewinding.error = None;
        }
        let (thread, permit) = (self.summary.id.clone(), self.pending.permit());
        let rewind = self
            .runs
            .call("wb_rewind_message", json!({"threadId": thread, "seq": seq}));
        cx.spawn_in(window, async move |this, cx| {
            let answer = rewind.await.unwrap_or_else(|_| Err("The rewind was cancelled.".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                if permit.check().is_err() || this.retired {
                    return;
                }
                match answer {
                    Ok(_) => {
                        this.rewinding = None;
                        let draft = crate::attachments::restored_images(&this.summary.id, seq, &images);
                        this.put_back(&text, draft, window, cx);
                        this.read_now();
                    }
                    Err(error) => {
                        if let Some(rewinding) = &mut this.rewinding {
                            rewinding.busy = false;
                            rewinding.error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A rewound message back in the composer, under what is already typed, its attachments with it.
    fn put_back(&mut self, text: &str, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().to_string();
        let value = restored_draft(&typed, text);
        self.input.update(cx, |input, cx| input.set_value(value, window, cx));
        // Images by their stable ids, so a repeated restore adds none twice; files as an attach adds them.
        let Draft { images, files, .. } = draft;
        crate::attachments::append_restored(
            &mut self.draft,
            Draft {
                images,
                ..Draft::default()
            },
        );
        if !files.is_empty() {
            let prepared = crate::attachments::Prepared {
                files,
                ..Default::default()
            };
            if let Some(problem) = crate::attachments::merge(&mut self.draft, prepared) {
                self.problem = Some(problem);
            }
        }
        self.draft_revision = self.draft_revision.wrapping_add(1);
        self.input.focus_handle(cx).focus(window, cx);
    }

    /// Read the store now, rather than at the next poll (`active`).
    pub(super) fn read_now(&self) {
        if let Some(wake) = &self.wake {
            let _ = wake.unbounded_send(());
        }
    }

    /// Edit message `seq` in place: its text goes in an editor where the message was.
    pub(super) fn start_edit(&mut self, seq: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.summary.status.busy() {
            return;
        }
        let Some((text, images)) = self.user_message(seq) else {
            return;
        };
        let input = cx.new(|cx| TextareaState::new(window, cx).submit_on_enter(true).auto_grow(2, 12));
        input.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
        // Enter sends and Shift+Enter is a new line, as in the composer and the session's editor.
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.send_edit(window, cx);
            }
        });
        let attachments = EditAttachments::new(
            crate::attachments::restored_images(&self.summary.id, seq, &images),
            crate::attachments::Target::Code,
        );
        self.rewinding = None;
        self.editing = Some(Editing {
            seq,
            input,
            attachments,
            busy: false,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editing.as_ref().is_some_and(|editing| editing.busy) {
            self.editing = None;
            self.input.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    /// Send the edited message: rewind to before it, then send the new text with the editor's attachments. A failed
    /// rewind keeps the editor open with the error; a send that fails after the rewind puts the text and attachments
    /// back in the composer.
    pub(super) fn send_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.summary.status.busy() {
            return;
        }
        let thread = self.summary.id.clone();
        let Some(editing) = self
            .editing
            .as_mut()
            .filter(|editing| !editing.busy && editing.attachments.attaching == 0)
        else {
            return;
        };
        let text = editing.input.read(cx).value().to_string();
        let draft = editing.attachments.draft.clone();
        let Some([EditCall::Rewind { seq, .. }, EditCall::Send { text, .. }]) =
            edit_calls(&thread, editing.seq, &text, editing.attachments.count())
        else {
            return;
        };
        editing.busy = true;
        editing.error = None;
        let (runs, permit) = (self.runs.clone(), self.pending.permit());
        let rewind = runs.call("wb_rewind_message", json!({"threadId": thread, "seq": seq}));
        cx.spawn_in(window, async move |this, cx| {
            let rewind = rewind.await.unwrap_or_else(|_| Err("The rewind was cancelled.".into()));
            let rewound = rewind.is_ok();
            let answer = match rewind {
                Ok(_) => message_editor::send_edited(runs, thread, text.clone(), draft.clone()).await,
                Err(error) => Err(error),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if permit.check().is_err() || this.retired {
                    return;
                }
                match answer {
                    Ok(_) => {
                        this.editing = None;
                        this.input.focus_handle(cx).focus(window, cx);
                        this.read_now();
                    }
                    Err(error) if rewound => {
                        this.editing = None;
                        this.put_back(&text, draft, window, cx);
                        this.problem = Some(error);
                        this.read_now();
                    }
                    Err(error) => {
                        if let Some(editing) = &mut this.editing {
                            editing.busy = false;
                            editing.error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
