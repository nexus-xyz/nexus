//! The open chat, as Desktop draws one: its messages in the centred column, and the composer floating over their foot.
//! An empty chat has the mark, the question and the composer in the middle. The pieces are Desktop's
//! (`nexus_desktop_ui::chat_message`, `composer_parts`, `floating_dock`).

use gpui_kit::component::input::Textarea;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::assets::APP_MARK;
use nexus_desktop_ui::buttons::{focusable, focusable_inside};
use nexus_desktop_ui::composer_parts::{self as composer, ComposerBody};
use nexus_desktop_ui::floating_dock::floating_dock;
use nexus_desktop_ui::message_text::MessageText;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{chat_message, code_block, external_link, frost, motion};
use nexus_desktop_values::chat_width::STANDARD_PX as CHAT_WIDTH;

use crate::app::{NexusWeb, narrow};
use crate::{direction, fonts};

/// What the composer asks for in an empty chat, and in one with messages (Desktop's word for it).
pub(crate) const ASK: &str = "Ask Nexus anything";
const REPLY: &str = "Reply";

/// How long Copy shows its check mark.
pub(crate) const COPIED_FOR: std::time::Duration = std::time::Duration::from_millis(1500);

/// The room at each side of the column: Desktop's, or less in a narrow window, where the text needs it.
fn gutter(window: &Window) -> Pixels {
    px(if narrow(window) { 16. } else { chat_message::GUTTER })
}

/// The chat's centred column, `gutter` in from its sides.
fn column(gutter: Pixels) -> Div {
    v_flex()
        .w_full()
        .max_w(px(CHAT_WIDTH) + gutter * 2.)
        .mx_auto()
        .px(gutter)
}

impl NexusWeb {
    /// Keeps the composer's placeholder on the open chat's state. Setting it draws the window again, so it is set only
    /// when it changes.
    pub(crate) fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = if self.open().is_empty() { ASK } else { REPLY };
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            self.composer
                .update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
        }
    }

    /// The main pane: the open chat, an empty one, or the page for a chat that is not there.
    pub(crate) fn render_chat(&self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chat = v_flex().relative().flex_1().min_w(px(0.)).h_full();
        if self.open().missing {
            return chat.child(self.not_found(palette, cx)).into_any_element();
        }
        if self.open().is_empty() {
            return chat.child(self.render_empty(palette, window, cx)).into_any_element();
        }
        let gutter = gutter(window);
        let away = !self.open().loading && !chat_message::near_bottom(&self.transcript);
        let dock = column(gutter)
            // The dock floats over the transcript: a press on the composer must not reach it, or it takes the focus.
            .block_mouse_except_scroll()
            .pb(px(chat_message::FOOT))
            .child(self.render_composer(palette, window, cx));
        chat.child(self.render_transcript(gutter, palette, cx))
            .child(frost::top_fade(palette))
            .when_some(motion::presence("chat-jump", away, cx), |chat, phase| {
                let jump =
                    focusable(chat_message::jump_button(palette), palette).on_click(cx.listener(|this, _, _, cx| {
                        this.transcript.scroll_to_bottom();
                        cx.notify();
                    }));
                let row = chat_message::jump_row(phase.menu("chat-jump", 6., jump));
                chat.child(chat_message::over_dock(self.dock.room(), row))
            })
            .child(floating_dock(dock, self.dock.clone(), palette, cx, |this, _| {
                // The transcript has not been laid out with the new room yet: one read to its end stays at its end.
                if chat_message::near_bottom(&this.transcript) {
                    this.transcript.scroll_to_bottom();
                }
            }))
            .into_any_element()
    }

    fn render_transcript(&self, gutter: Pixels, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open();
        let answering = open.streaming.is_some();
        let last = open.messages.len().saturating_sub(1);
        let rows = open.messages.iter().enumerate().map(|(index, message)| {
            if message.role == "user" {
                self.render_question(index, &message.content, palette, cx)
            } else {
                let actions = self.render_actions(index, index == last && !answering, palette, cx);
                v_flex()
                    .group(group(index))
                    .w_full()
                    .gap(px(8.))
                    .child(answer(index, &message.content, false, palette))
                    .child(actions)
                    .into_any_element()
            }
        });
        let streaming = open.streaming.as_ref().map(|text| {
            let index = open.messages.len();
            if text.is_empty() {
                chat_message::thinking(index, palette).into_any_element()
            } else {
                answer(index, text, true, palette).into_any_element()
            }
        });
        let loading = open.loading.then(|| chat_message::loading(palette).into_any_element());
        let error = self
            .error
            .clone()
            .map(|error| error_row(error, palette).into_any_element());
        let rows = rows
            .chain(streaming)
            .chain(loading)
            .chain(error)
            .enumerate()
            .map(|(ix, row)| div().w_full().pt(chat_message::space_over(ix == 0)).child(row))
            .collect::<Vec<_>>();
        div()
            .id("transcript")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.transcript)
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
            .child(
                column(gutter)
                    // Room for the composer floating over the transcript's foot.
                    .pb(px(chat_message::TAIL) + self.dock.room())
                    .children(rows),
            )
    }

    /// The person's message in its bubble on the right, with Copy under it on hover.
    fn render_question(&self, index: usize, text: &str, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let text: SharedString = text.to_string().into();
        // Right-to-left text (Arabic, Hebrew, ...) aligns right, as a browser's `dir="auto"` does (`direction`).
        let right = direction::right_to_left(&text);
        v_flex()
            .group(group(index))
            .w_full()
            .items_end()
            .gap(px(4.))
            .child(
                chat_message::question_bubble(palette)
                    .when(right, |bubble| bubble.text_right())
                    .child(MessageText::new(("question-text", index), text)),
            )
            .child(self.render_actions(index, false, palette, cx))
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
                    .when(always, |copy| focusable_inside(copy, palette))
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_message(index, cx))),
            )
    }

    pub(crate) fn copy_message(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(message) = self.open().messages.get(index) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(message.content.clone()));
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

    /// Desktop's one-line composer. The browser attaches no files yet, so it has the text and Send.
    fn render_composer(&self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.composer.read(cx).value().trim().is_empty();
        let focused = self.composer.focus_handle(cx).is_focused(window);
        let ready = !empty && self.open().streaming.is_none();
        let send = composer::send_circle("send", ready, palette)
            .aria_label("Send")
            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
            .into_any_element();
        let body = ComposerBody {
            textarea: Textarea::new(&self.composer).appearance(false),
            empty,
            stacked: self.composer_stacked.clone(),
            attach: None,
            chips: None,
            tools: vec![send],
        };
        let shell = composer::composer_shell(false, palette).children(composer::composer_body(true, body));
        crate::composer::keys().child(composer::composer_frame(shell, focused, palette))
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

/// A failure, at the transcript's foot, with Copy, as Desktop's chat shows one.
fn error_row(error: SharedString, palette: Palette) -> impl IntoElement {
    h_flex()
        .gap(px(10.))
        .text_sm()
        .child(div().min_w(px(0.)).text_color(palette.destructive).child(error.clone()))
        .child(code_block::copy_button(error, palette))
}
