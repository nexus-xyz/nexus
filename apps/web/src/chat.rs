//! The open chat, as Desktop draws one: its messages in the centred column, and the composer floating over their foot.
//! An empty chat has the mark, the question and the composer in the middle. The pieces are Desktop's
//! (`nexus_desktop_ui::chat_message`, `composer_parts`, `floating_dock`).

use gpui_kit::component::input::Textarea;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::prompts::keys::ApprovalKeys;
use nexus_desktop_ui::assets::APP_MARK;
use nexus_desktop_ui::buttons::{self, focusable};
use nexus_desktop_ui::composer_parts::{self as composer, ComposerBody};
use nexus_desktop_ui::composer_strip::{strip_row, strip_tier};
use nexus_desktop_ui::floating_dock::floating_dock;
use nexus_desktop_ui::message_text::MessageText;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{chat_message, code_block, external_link, frost, motion};
use nexus_desktop_values::chat_width::STANDARD_PX as CHAT_WIDTH;

use crate::app::{NexusWeb, narrow};
use crate::composer::{PageDown, PageUp, Stop};
use crate::lines::{Kind, Line};
use crate::transcript::Move;
use crate::{direction, fonts, shell};

/// What the composer asks for in an empty chat, and in one with messages (Desktop's word for it).
pub(crate) const ASK: &str = "Ask Nexus anything";
const REPLY: &str = "Reply";
/// In a Code session, and while its agent works. Desktop's words.
const REPLY_CODE: &str = "Reply to the agent";
const QUEUE_CODE: &str = "Enter queues for after this turn";

/// How long Copy shows its check mark.
pub(crate) const COPIED_FOR: std::time::Duration = std::time::Duration::from_millis(1500);

/// The room at each side of the column: Desktop's, or less in a narrow window, where the text needs it.
fn gutter(window: &Window) -> Pixels {
    px(if narrow(window) { 16. } else { chat_message::GUTTER })
}

/// The chat's centred column, `gutter` in from its sides.
pub(crate) fn column(gutter: Pixels) -> Div {
    v_flex()
        .w_full()
        .max_w(px(CHAT_WIDTH) + gutter * 2.)
        .mx_auto()
        .px(gutter)
}

/// The height of the composer's dock with one line in it: the box, its strip and the room under them. The first frame
/// of a chat leaves this much room, so its last message does not start under the composer and jump up a frame later.
pub(crate) const RESTING_DOCK: f32 = 44. + STRIP + chat_message::FOOT;

/// The height of the strip under the box, with its chips or before they are known, so nothing jumps when they come.
const STRIP: f32 = 32.;

impl NexusWeb {
    /// Keeps the composer's placeholder on the open chat's state. Setting it draws the window again, so it is set only
    /// when it changes.
    pub(crate) fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open();
        let placeholder = match open.code {
            true if open.stoppable => QUEUE_CODE,
            true => REPLY_CODE,
            false if open.is_empty() => ASK,
            false => REPLY,
        };
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            self.composer
                .update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
        }
    }

    /// The main pane: the open chat, an empty one, or the page for a chat that is not there.
    pub(crate) fn render_chat(&self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chat = v_flex()
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .on_key_down(cx.listener(Self::scroll_by_key))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.scroll(Move::PageUp, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.scroll(Move::PageDown, cx)))
            .on_action(cx.listener(Self::on_stop));
        if self.open().missing {
            return chat.child(self.not_found(palette, cx)).into_any_element();
        }
        if self.open().is_empty() {
            return chat.child(self.render_empty(palette, window, cx)).into_any_element();
        }
        let gutter = gutter(window);
        if let Some(code) = self.code.clone() {
            let composer = v_flex()
                .w_full()
                .child(self.render_queue(palette, cx))
                .child(self.render_composer(palette, window, cx))
                .into_any_element();
            let page = code.update(cx, |code, cx| code.page(composer, gutter, palette, window, cx));
            return chat
                .capture_key_down(cx.listener(Self::code_key))
                .child(page)
                .into_any_element();
        }
        let away = !self.open().loading && self.transcript.is_away();
        let dock = column(gutter)
            // The dock floats over the transcript: a press on the composer must not reach it, or it takes the focus.
            .block_mouse_except_scroll()
            .pb(px(chat_message::FOOT))
            .child(self.render_queue(palette, cx))
            .child(self.render_composer(palette, window, cx));
        chat.child(self.render_transcript(gutter, palette, cx))
            .child(frost::top_fade(palette))
            .when_some(motion::presence("chat-jump", away, cx), |chat, phase| {
                let jump =
                    focusable(chat_message::jump_button(palette), palette).on_click(cx.listener(|this, _, _, cx| {
                        this.transcript.to_end();
                        cx.notify();
                    }));
                let row = chat_message::jump_row(phase.menu("chat-jump", 6., jump));
                chat.child(chat_message::over_dock(self.dock.room(), row))
            })
            .child(floating_dock(dock, self.dock.clone(), palette, cx, |app, _| {
                app.transcript.tail_changed();
            }))
            .into_any_element()
    }

    fn render_transcript(&self, gutter: Pixels, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let item = cx.processor(move |app: &mut Self, ix: usize, _, cx| {
            let row = column(gutter).debug_selector(|| group(ix).to_string());
            let row = if ix < app.open().rows() {
                let row = row.pt(chat_message::space_over(ix == 0));
                row.child(app.render_message(ix, palette, cx))
            } else {
                row.child(app.render_tail(palette, cx))
            };
            // The list lays an item out by itself, where the column's own margins do not center it.
            div().w_full().child(row).into_any_element()
        });
        div()
            .id("transcript")
            .debug_selector(|| "transcript".into())
            .flex_1()
            .min_h(px(0.))
            // A press on an answer focuses its text view. A press between messages focuses the transcript: with the
            // composer focused, Ctrl or Cmd + C would copy the composer's empty selection instead. The window's Copy
            // then copies what the drag selected.
            .track_focus(&self.transcript_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.transcript_focus.contains_focused(window, cx) {
                        this.transcript_focus.focus(window, cx);
                    }
                }),
            )
            .child(list(self.transcript.list.clone(), item).size_full())
    }

    /// Message `index`, or the answer that streams after the last one.
    fn render_message(&self, index: usize, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.open();
        let Some(message) = open.messages.get(index) else {
            let text = open.streaming.as_deref().unwrap_or_default();
            return if text.is_empty() {
                chat_message::thinking(index, palette).into_any_element()
            } else {
                answer(index, text, true, palette).into_any_element()
            };
        };
        match message.kind {
            Kind::Question => return self.render_question(index, message, palette, cx),
            Kind::Note | Kind::Error => return note(message.text.clone(), palette).into_any_element(),
            Kind::Answer => {}
        }
        let latest = index + 1 == open.messages.len() && open.streaming.is_none();
        v_flex()
            .group(group(index))
            .w_full()
            .gap(px(8.))
            .child(answer(index, &message.text, false, palette))
            .child(self.render_actions(index, latest, palette, cx))
            .into_any_element()
    }

    /// What follows the last message: the loading lines, a failure, and the room for the composer over the
    /// transcript's foot.
    fn render_tail(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open();
        let over = |first| div().w_full().pt(chat_message::space_over(first));
        let first = open.rows() == 0;
        v_flex()
            .pb(px(chat_message::TAIL) + self.dock.room())
            .when(open.loading, |tail| {
                let lines = over(first).debug_selector(|| "loading".into());
                tail.child(lines.child(chat_message::loading(palette)))
            })
            .children(
                self.error
                    .clone()
                    .map(|error| over(first).child(self.render_error(error, palette, cx))),
            )
    }

    /// What is wrong, and Try again when there is something to try: the rest comes back by itself.
    fn render_error(&self, error: SharedString, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let again = self.open().again && self.open().trouble.as_ref() == Some(&error);
        error_row(error, palette).when(again, |row| {
            row.child(
                buttons::button("try-again", "Try again", palette)
                    .on_click(cx.listener(|this, _, _, cx| this.try_again(cx))),
            )
        })
    }

    /// Page Up, Page Down, Home and End scroll the open chat, as in any web page. Home and End belong to the message while
    /// the composer has focus, and its Page Up and Page Down come as actions.
    fn scroll_by_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" && !self.shell.has_menu() {
            return self.on_stop(&Stop, window, cx);
        }
        if keystroke.modifiers.modified() || self.composer.focus_handle(cx).is_focused(window) {
            return;
        }
        if let Some(key) = Move::of(&keystroke.key) {
            let transcript = match &self.code {
                Some(code) => code.read(cx).focus.clone(),
                None => self.transcript_focus.clone(),
            };
            hold_focus(&transcript, window, cx);
            self.scroll(key, cx);
            cx.stop_propagation();
        }
    }

    /// A key in a Code session: what the agent asks takes it first.
    fn code_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.composer.focus_handle(cx).is_focused(window) {
            // A permission that comes right after does not take the next Enter.
            ApprovalKeys::note_typed();
        }
        let Some(code) = self.code.clone().filter(|_| !self.shell.has_menu()) else {
            return;
        };
        if code.update(cx, |code, cx| code.key(event, window, cx)) {
            cx.stop_propagation();
        }
    }

    fn scroll(&mut self, key: Move, cx: &mut Context<Self>) {
        match &self.code {
            Some(code) => code.update(cx, |code, cx| code.scroll(key, cx)),
            None => self.transcript.scroll(key),
        }
        cx.notify();
    }

    /// The person's message in its bubble on the right, with Copy under it on hover.
    fn render_question(&self, index: usize, line: &Line, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let text = line.text.clone();
        let words = !text.trim().is_empty();
        // Right-to-left text (Arabic, Hebrew, ...) aligns right, as a browser's `dir="auto"` does (`direction`).
        let right = direction::right_to_left(&text);
        v_flex()
            .group(group(index))
            .w_full()
            .items_end()
            .gap(px(4.))
            .when(words, |row| {
                row.child(
                    chat_message::question_bubble(palette)
                        .when(right, |bubble| bubble.text_right())
                        .child(MessageText::new(("question-text", index), text)),
                )
            })
            .children(line.files.clone().map(|files| note(files, palette).text_right()))
            .when(words, |row| row.child(self.render_actions(index, false, palette, cx)))
            .into_any_element()
    }

    /// What a message offers: Copy, on hover, and always under the latest answer.
    fn render_actions(&self, index: usize, always: bool, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let copied = self.copied == Some(index);
        let icon = if copied { IconName::Check } else { IconName::Copy };
        h_flex()
            .when(!always && !copied, |row| {
                row.opacity(0.).group_hover(group(index), |style| style.opacity(1.))
            })
            .child(
                chat_message::action_button(("copy", index), icon, "Copy", palette)
                    // The latest answer's Copy always shows, so Tab reaches it.
                    .when(always, |copy| focusable(copy, palette))
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_message(index, cx))),
            )
    }

    pub(crate) fn copy_message(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(message) = self.open().messages.get(index) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(message.text.to_string()));
        self.copied = Some(index);
        self._copied_reset = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            // The window may be gone.
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// An empty chat: the mark, the question and the composer together in the middle.
    fn render_empty(&self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gutter = gutter(window);
        let head = v_flex()
            .w_full()
            .items_center()
            .child(
                svg()
                    .path(APP_MARK)
                    .size(px(chat_message::MARK))
                    .flex_none()
                    .text_color(palette.foreground),
            )
            .debug_selector(|| "greeting".into())
            .child(chat_message::launch_question(palette));
        v_flex()
            .flex_1()
            .justify_center()
            .items_center()
            .py(px(48.))
            .gap(px(20.))
            .child(motion::arrive(head, "empty-heading", 6.))
            .child(
                column(gutter)
                    .gap(px(8.))
                    .child(self.render_composer(palette, window, cx))
                    .children(self.error.clone().map(|error| error_row(error, palette))),
            )
    }

    /// The line under the composer's box, as Desktop's: where a new session runs on the left, its model on the right.
    fn render_strip(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sidebar = if self.sidebar_open(window) && !narrow(window) {
            shell::sidebar_width(window)
        } else {
            0.
        };
        let room = f32::from(window.viewport_size().width - gutter(window) * 2.) - sidebar;
        let tier = strip_tier(room.min(CHAT_WIDTH));
        let place = self
            .open()
            .is_empty()
            .then(|| self.render_where(tier, palette, window, cx))
            .flatten();
        let two_rows = tier.two_rows && place.is_some();
        let model = self.picks_model(cx).then(|| self.model_menu.clone().into_any_element());
        strip_row(
            place.map(IntoElement::into_any_element),
            div(),
            model.into_iter().collect(),
            two_rows,
        )
        .min_h(px(STRIP))
    }

    /// Desktop's composer: the images and files, the text and its buttons on one line, and the strip under the box.
    fn render_composer(&self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.composer.read(cx).value().trim().is_empty();
        let focused = self.composer.focus_handle(cx).is_focused(window);
        let nothing = empty && self.drafts.images(&self.open().id).is_empty();
        let ready = !nothing && !self.composer_waits();
        let body = ComposerBody {
            overlay: None,
            textarea: Textarea::new(&self.composer).appearance(false),
            empty,
            stacked: self.composer_stacked.clone(),
            attach: self.attach_button(palette, cx),
            chips: None,
            tools: self.composer_buttons(nothing, ready, palette, cx),
        };
        let shell = composer::composer_shell(false, palette)
            .children(self.render_images(palette, cx))
            .children(composer::composer_body(true, body));
        let keys = self.takes_skill_keys(crate::composer::keys(), window, cx);
        Self::takes_paste(keys, cx)
            .children(self.render_skills(palette, window, cx))
            .children(self.paste_note.clone().map(|note| crate::paste::note(note, palette)))
            .child(
                div()
                    .relative()
                    .child(composer::composer_frame(shell, focused, palette))
                    .children(self.drop_overlay(palette)),
            )
            .child(self.render_strip(palette, window, cx))
    }
}

/// Moves the focus from an answer to the transcript. A press on an answer focuses it, and an answer that scrolls out of
/// sight is not drawn: the keys would then go nowhere. What the person selected stays selected.
pub(crate) fn hold_focus(transcript: &FocusHandle, window: &mut Window, cx: &mut App) {
    if transcript.contains_focused(window, cx) && !transcript.is_focused(window) {
        transcript.focus(window, cx);
    }
}

/// The hover group of the message at `index`: its actions show while the pointer is on it.
fn group(index: usize) -> SharedString {
    format!("message-{index}").into()
}

/// An answer's Markdown. While it streams, its new words fade in.
fn answer(index: usize, text: &str, streaming: bool, palette: Palette) -> Div {
    // A new fallback font changes the id, so the answer shapes again with it (fonts::loaded).
    let id = ElementId::NamedInteger(format!("message-{}", fonts::loaded()).into(), index as u64);
    let view = external_link::message_markdown(id, text.to_string().into())
        .selectable(true)
        .stream_fade(streaming);
    let answer = chat_message::answer(view, palette);
    if direction::right_to_left(text) {
        answer.text_right()
    } else {
        answer
    }
}

/// A step this version cannot show, said in its place.
fn note(text: SharedString, palette: Palette) -> Div {
    div().w_full().text_sm().text_color(palette.muted).child(text)
}

/// A failure, at the transcript's foot, with Copy, as Desktop's chat shows one.
fn error_row(error: SharedString, palette: Palette) -> Div {
    h_flex()
        .gap(px(10.))
        .text_sm()
        .child(div().min_w(px(0.)).text_color(palette.destructive).child(error.clone()))
        .child(code_block::copy_button(error, palette))
}
