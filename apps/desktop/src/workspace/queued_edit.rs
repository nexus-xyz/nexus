//! Rewriting a queued message in the composer (design page "Edit a queued message in the composer"). The pencil on an
//! "On queue" row moves the message into the composer: its words, and its files as the composer's own chips. The row
//! stays in its place and says "Editing". The other rows rest, dimmed. The queue holds until the edit ends
//! (`queue_hold.rs`).
//!
//! The person's own draft is never lost. The edit has a draft key of its own ([`edit_key`]), so the drafts store parks
//! the session's draft under the session's key while the edit shows, and gives it back when the edit ends
//! (`drafts.rs`). A `draft-` key stays in memory and never reaches the disk. A place with no store keeps the draft in
//! the edit itself.
//!
//! - Save (Enter, the Save pill): words only go in one call that rewrites the message and lets the queue go
//!   ([`QueueHold::save`]). Files and images go with `wb_queue_edit` once uploaded, as a sent message's do.
//! - Cancel (Esc, ✕ on the head or the row): the message and the queue go on as they were.
//! - The message left the queue another way (sent now, taken back, from another device): the edit stays as the
//!   session's draft, in front of the parked one, with a note.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::json;

use super::attached_files::SentFile;
use super::drafts::ParkedDraft;
use super::queue_hold::QueueHold;
use super::runs::Runs;
use super::{View, Workspace, code_dock, message_editor};
use crate::attachments::{self, Draft};
use crate::code::Block;
use crate::i18n::tr;
use crate::palette::Palette;

/// How far the other queued rows fade while one is rewritten: still readable, plainly at rest.
pub(super) const RESTING_OPACITY: f32 = 0.5;

/// The composer's note when the message left the queue while it was being rewritten.
pub(super) const LEFT_QUEUE: &str = "That message already left the queue. Your edit is still here as a new message.";

/// A queued message being rewritten in the composer. While it lives, the queue holds.
pub(super) struct QueuedEdit {
    hold: QueueHold,
    /// The message as the edit found it, to tell an unchanged Save.
    before: Before,
    /// The person's draft, kept here when the place has no drafts store to park it in.
    stashed: Option<ParkedDraft>,
    /// A Save with files or images is on its way.
    saving: bool,
}

impl QueuedEdit {
    pub(super) fn seq(&self) -> i64 {
        self.hold.seq()
    }
}

/// A queued message's words and the names of its files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Before {
    pub text: String,
    pub files: Vec<String>,
}

/// How the edit ends.
enum Outcome {
    /// Nothing changes: the hold goes and the queue goes on.
    Cancel,
    /// New words: one call rewrites the message and lets the queue go.
    Save(String),
    /// A `wb_queue_edit` with files or images already rewrote it and let the queue go.
    Saved,
}

/// The edit's own draft key: apart from the session's, and kept in memory only (`draft-`, `drafts/model.rs`).
pub(super) fn edit_key(thread: &str, seq: i64) -> String {
    format!("draft-queued-edit:{thread}:{seq}")
}

/// Whether a Save changes the message: other words, other files, or an image added.
pub(super) fn changed(before: &Before, text: &str, files: &[String], images: usize) -> bool {
    images > 0 || before.text.trim() != text.trim() || before.files != files
}

/// Whether Save can go: words or an attachment to keep, no attach still being read, no Save under way.
pub(super) fn can_save(text: &str, attachments: usize, attaching: usize, saving: bool) -> bool {
    !saving && attaching == 0 && (!text.trim().is_empty() || attachments > 0)
}

/// The draft the edit shows when the message left the queue: the edit first, then the person's own words and files.
pub(super) fn carried(edit: ParkedDraft, mine: ParkedDraft) -> ParkedDraft {
    let text = match (edit.text.trim(), mine.text.trim()) {
        (_, "") => edit.text,
        ("", _) => mine.text,
        _ => format!("{}\n\n{}", edit.text, mine.text),
    };
    let mut images = edit.images;
    images.extend(mine.images);
    let mut files = edit.files;
    files.extend(mine.files);
    ParkedDraft {
        text,
        images,
        files,
        problem: None,
    }
}

/// The row of the message being rewritten: an "Editing" tag and where the edit is. Its ✕ follows.
pub(super) fn editing_row(id: impl Into<ElementId>, classic: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .debug_selector(|| "queued-editing-row".into())
        .w_full()
        .h(px(32.))
        .px(px(4.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(palette.hover)
        .border_1()
        .border_color(palette.border)
        .text_size(px(13.5))
        .text_color(palette.faint)
        .child(
            h_flex()
                .flex_none()
                .h(px(20.))
                .px(px(8.))
                .gap(px(4.))
                .rounded_full()
                .border_1()
                .border_color(palette.border)
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.foreground)
                .child(Icon::new(Lucide::Pencil).size(px(11.)).text_color(palette.muted))
                .child(tr("Editing")),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(if classic {
            tr("Editing below")
        } else {
            tr("Editing in the composer")
        }))
}

/// Under the tray's rows while one is rewritten: the queue waits.
pub(super) fn hold_note(palette: Palette) -> AnyElement {
    h_flex()
        .px(px(6.))
        .pt(px(2.))
        .pb(px(4.))
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(Icon::new(Lucide::Pause).size(px(12.)).text_color(palette.faint))
        .child(tr("The queue waits while you edit"))
        .into_any_element()
}

/// A key's name in a hairline cap ("Esc").
fn keycap(key: &'static str, palette: Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .text_size(px(11.))
        .text_color(palette.muted)
        .child(key)
}

/// Rewrite queued message `seq` with `text` and what the edit attached: files uploaded as a sent message's are
/// (`message_editor::upload_files`), then one `wb_queue_edit` that also lets the queue go.
pub(super) async fn save_with(runs: Runs, thread: String, seq: i64, text: String, draft: Draft) -> Result<(), String> {
    let images = attachments::session_images(&draft);
    let files = message_editor::upload_files(&runs, &thread, &draft).await?;
    runs.call(
        "wb_queue_edit",
        json!({"threadId": thread, "seq": seq, "text": text, "images": images, "files": files}),
    )
    .await
    .unwrap_or_else(|_| Err("The rewrite's answer was lost. Read the queue before you try again.".into()))
    .map(drop)
}

impl Workspace {
    /// Whether a queued message is being rewritten in the composer: a Code session's, or a Gateway chat's
    /// (`chat_queue.rs`).
    pub(super) fn queued_editing(&self) -> bool {
        self.queued_edit().is_some() || self.chat_rewriting()
    }

    fn queued_edit(&self) -> Option<&QueuedEdit> {
        match &self.view {
            View::Code(view) => view.dock.queued_edit.as_ref(),
            _ => None,
        }
    }

    fn queued_edit_mut(&mut self) -> Option<&mut QueuedEdit> {
        match &mut self.view {
            View::Code(view) => view.dock.queued_edit.as_mut(),
            _ => None,
        }
    }

    /// Whether the open session is `thread` and rewrites `seq`: a Save's answer lands only on its own edit.
    fn rewrites(&self, thread: &str, seq: i64) -> bool {
        matches!(&self.view, View::Code(view) if view.id == thread && view.dock.rewriting() == Some(seq))
    }

    /// The pencil on an "On queue" row: move message `seq` (`text`) into the composer. The person's draft is parked
    /// first, and comes back when the edit ends.
    pub(super) fn edit_queued(&mut self, seq: i64, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.queued_edit().is_some_and(|edit| edit.saving) {
            return;
        }
        // Another row's edit ends first, as its Cancel.
        if self.queued_edit().is_some() {
            self.end_queued_edit(Outcome::Cancel, window, cx);
        }
        let View::Code(view) = &self.view else {
            return;
        };
        let thread = view.id.clone();
        let Some(runs) = self.runs(&thread) else {
            return;
        };
        // What the person typed is in the store now, under the session's key. With no store, the edit keeps it.
        self.sync_draft(window, cx);
        let stashed = self.draft_owner(cx).is_none().then(|| self.capture_draft(cx));
        // Its files come back as chips when they are all still on this computer, as a sent message's Edit.
        let (body, files) = super::attached_files::restorable(text, std::path::Path::is_file);
        let before = Before {
            text: body.clone(),
            files: files.iter().map(|file| file.name.clone()).collect(),
        };
        let View::Code(view) = &mut self.view else {
            return;
        };
        view.dock.fresh = None;
        view.dock.queued_edit = Some(QueuedEdit {
            hold: QueueHold::new(runs, thread, seq),
            before,
            stashed,
            saving: false,
        });
        self.composer.set_note(None, cx);
        // The edit's own key: the store parks the session's draft and the composer shows the message.
        self.sync_draft(window, cx);
        self.replace_draft(
            ParkedDraft {
                text: body,
                ..Default::default()
            },
            window,
            cx,
        );
        self.attach(files.iter().map(SentFile::incoming).collect(), cx);
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Enter or Save while a queued message is rewritten, in a Code session or a Gateway chat. True when an edit
    /// was open: the keys were its.
    pub(super) fn save_queued_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.view {
            View::Code(_) => self.save_code_edit(window, cx),
            View::Chat => self.save_chat_rewrite(window, cx),
            _ => false,
        }
    }

    fn save_code_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.queued_edit() else {
            return false;
        };
        let text = self.composer.text.read(cx).value().trim().to_string();
        let attaching = self.composer.state(cx).attaching;
        if !can_save(&text, self.draft.all().count(), attaching, edit.saving) {
            return true;
        }
        let files: Vec<String> = self.draft.files.iter().map(|file| file.name.clone()).collect();
        if !changed(&edit.before, &text, &files, self.draft.images.len()) {
            self.end_queued_edit(Outcome::Cancel, window, cx);
            return true;
        }
        if self.draft.is_empty() {
            self.end_queued_edit(Outcome::Save(text), window, cx);
            return true;
        }
        let View::Code(view) = &self.view else {
            return true;
        };
        let (thread, seq) = (view.id.clone(), edit.seq());
        let Some(runs) = self.runs(&thread) else {
            return true;
        };
        let draft = Draft {
            images: self.draft.images.clone(),
            files: self.draft.files.clone(),
            ..Default::default()
        };
        if let Some(edit) = self.queued_edit_mut() {
            edit.saving = true;
        }
        self.composer.set_note(None, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let saved = save_with(runs, thread.clone(), seq, text, draft).await;
            let landed = this.update_in(cx, |this, window, cx| {
                if !this.rewrites(&thread, seq) {
                    return;
                }
                match saved {
                    Ok(()) => this.end_queued_edit(Outcome::Saved, window, cx),
                    Err(error) => {
                        if let Some(edit) = this.queued_edit_mut() {
                            edit.saving = false;
                        }
                        this.composer.set_note(Some(error.into()), cx);
                        cx.notify();
                    }
                }
            });
            if landed.is_err() {
                log::debug!("a queued message's rewrite outlived its window");
            }
        })
        .detach();
        true
    }

    /// Esc, or ✕ on the composer's head or the row. True when an edit was open: the keys were its.
    pub(super) fn cancel_queued_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if matches!(self.view, View::Chat) {
            return self.cancel_chat_rewrite(window, cx);
        }
        match self.queued_edit() {
            None => false,
            Some(edit) if edit.saving => true,
            Some(_) => {
                self.end_queued_edit(Outcome::Cancel, window, cx);
                true
            }
        }
    }

    /// Close the edit: its draft empties, the hold goes as `outcome` says, and the person's draft comes back.
    fn end_queued_edit(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        // Nothing of the edit stays under its key.
        self.replace_draft(ParkedDraft::default(), window, cx);
        let View::Code(view) = &mut self.view else {
            return;
        };
        let Some(edit) = view.dock.queued_edit.take() else {
            return;
        };
        let seq = edit.seq();
        let saved = match outcome {
            Outcome::Cancel => false,
            Outcome::Save(text) => {
                edit.hold.save(text);
                true
            }
            Outcome::Saved => {
                edit.hold.edited();
                true
            }
        };
        if saved {
            view.dock.fresh = Some(seq);
        }
        // Back to the session's key: the store gives its parked draft back.
        self.sync_draft(window, cx);
        if let Some(mine) = edit.stashed {
            self.put_draft_on_screen(mine, window, cx);
        }
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// After each change: a message rewritten here that left the queue another way ends its edit. The edit stays as
    /// the session's draft, in front of the person's, with a note.
    pub(super) fn follow_queued_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &self.view else {
            return;
        };
        let Some(edit) = &view.dock.queued_edit else {
            return;
        };
        let seq = edit.seq();
        let waiting = view
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Queued { seq: queued, .. } if *queued == seq));
        if edit.saving || waiting {
            return;
        }
        let mut stashed = None;
        // `carry_draft` moves what the composer shows to the session's key, in front of the parked draft.
        self.carry_draft(
            |this, _, _| {
                if let View::Code(view) = &mut this.view
                    && let Some(edit) = view.dock.queued_edit.take()
                {
                    // Nothing waits under that number: no hold to let go.
                    edit.hold.edited();
                    stashed = edit.stashed;
                }
            },
            window,
            cx,
        );
        if let Some(mine) = stashed {
            let edit = self.capture_draft(cx);
            self.put_draft_on_screen(carried(edit, mine), window, cx);
        }
        self.composer.set_note(Some(tr(LEFT_QUEUE)), cx);
        cx.notify();
    }

    /// The composer's head while a queued message is rewritten in it, in a Code session or a Gateway chat.
    pub(super) fn render_queued_edit_head(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.queued_editing() {
            return None;
        }
        // A chat's rows are in the box, as the classic composer's: no tray says the queue waits, so the head does.
        let classic = matches!(self.view, View::Chat) || !crate::paths::minimal_composer();
        Some(edit_head(
            "queued-edit",
            classic,
            palette,
            cx.listener(|this, _, window, cx| {
                this.cancel_queued_edit(window, cx);
            }),
        ))
    }

    /// Save, in the place of Stop, Send now and Send while a queued message is rewritten: the box's one primary.
    pub(super) fn render_queued_save(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let saving = self.queued_edit().is_some_and(|edit| edit.saving);
        let text = self.composer.text.read(cx).value();
        let enabled = can_save(
            &text,
            self.draft.all().count(),
            self.composer.state(cx).attaching,
            saving,
        );
        save_pill(
            "queued-edit-save",
            enabled,
            saving,
            palette,
            cx.listener(|this, _, window, cx| {
                this.save_queued_edit(window, cx);
            }),
        )
    }
}

/// The head of a composer that holds a queued message's rewrite: what the box holds, and how to leave it. `id` names
/// the head (`{id}-head`) and its ✕ (`{id}-close`). `classic`: the box has no tray to say the queue waits.
pub(super) fn edit_head(
    id: &'static str,
    classic: bool,
    palette: Palette,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let head: SharedString = format!("{id}-head").into();
    let selector = head.clone();
    h_flex()
        .id(ElementId::Name(head))
        .debug_selector(move || selector.to_string())
        .w_full()
        .pt(px(8.))
        .pl(px(14.))
        .pr(px(8.))
        .gap(px(8.))
        .text_size(px(12.))
        .text_color(palette.faint)
        .child(
            h_flex()
                .flex_none()
                .gap(px(6.))
                .text_color(palette.muted)
                .font_weight(FontWeight::MEDIUM)
                .child(Icon::new(Lucide::Pencil).size(px(13.)).text_color(palette.muted))
                .child(tr("Editing a queued message")),
        )
        .when(classic, |head| head.child(tr("· the queue waits")))
        .child(div().flex_1())
        .child(keycap("Esc", palette))
        .child(tr("to cancel"))
        .child(
            code_dock::icon_button(SharedString::from(format!("{id}-close")), Lucide::X, palette)
                .tooltip(|window, cx| Tooltip::new(tr("Cancel the edit")).build(window, cx))
                .on_click(close),
        )
        .into_any_element()
}

/// Save, filled: the one primary of a box that holds a queued message's rewrite. `id` is also its debug selector.
pub(super) fn save_pill(
    id: &'static str,
    enabled: bool,
    saving: bool,
    palette: Palette,
    save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(28.))
        .ml(px(4.))
        .pl(px(10.))
        .pr(px(12.))
        .gap(px(6.))
        .flex_none()
        .rounded_full()
        .bg(palette.primary)
        .text_color(palette.primary_foreground)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .when(!enabled, |button| button.opacity(0.4))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .active(|style| style.opacity(0.72))
        })
        .tooltip(|window, cx| Tooltip::new(tr("Save the edit (Enter)")).build(window, cx))
        .child(
            Icon::new(Lucide::Check)
                .size(px(14.))
                .text_color(palette.primary_foreground),
        )
        .child(if saving { tr("Saving…") } else { tr("Save") })
        .on_click(save)
        .into_any_element()
}

#[cfg(test)]
#[path = "queued_edit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "queued_edit_view_tests.rs"]
mod view_tests;
