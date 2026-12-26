//! One chat message as the transcript draws it: the person's question in its bubble (`.msg-user`), and an answer as
//! Markdown (`.prose`, `prose.rs`). Desktop's chat (`workspace/transcript.rs`) and the browser app (`apps/web`) both
//! draw messages through these, so they look the same in both. The states around the messages are here too: the empty
//! chat's question, the thinking line, the loading lines, a message's actions and the arrow back to the latest.

use gpui_kit::component::text::TextView;
use gpui_kit::component::{Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::buttons::glyph;
use crate::motion;
use crate::palette::Palette;
use crate::prose::prose;
use crate::tooltip::Tip as _;

/// A message's text size and line height, 14/22.
pub const TEXT: f32 = 14.;
pub const LINE: f32 = 22.;

/// The person's message (`.msg-user`): no ring, the bubble tone, 14/22, at most 80% of the column. Add its text.
pub fn question_bubble(palette: Palette) -> Div {
    div()
        .relative()
        .max_w(relative(0.8))
        .px(px(14.))
        .py(px(8.))
        .rounded(px(12.))
        .bg(palette.bubble)
        .text_size(px(TEXT))
        .line_height(px(LINE))
}

/// An answer: `view`'s Markdown in the prose styles (inline code, code blocks with Copy, tables), 14/22, the column's
/// whole width. The caller sets up `view` (its state, links, selection).
pub fn answer(view: TextView, palette: Palette) -> Div {
    div()
        .w_full()
        .text_size(px(TEXT))
        .line_height(px(LINE))
        .child(prose(view, palette))
}

/// The room at each side of the transcript's column and of the composer under it.
pub const GUTTER: f32 = 24.;

/// The space over a message: more over the first one, under the window's head.
pub fn space_over(first: bool) -> Pixels {
    px(if first { 28. } else { 24. })
}

/// The space the transcript leaves under its last message, over the composer.
pub const TAIL: f32 = 36.;

/// The space under the composer, at the window's foot.
pub const FOOT: f32 = 28.;

/// How close to the bottom still counts as reading the latest.
const NEAR_BOTTOM: f32 = 48.;

/// Whether the transcript shows its end (as of the last frame), or does not scroll at all.
pub fn near_bottom(scroll: &ScrollHandle) -> bool {
    let max = scroll.max_offset().y;
    max <= px(NEAR_BOTTOM) || -scroll.offset().y >= max - px(NEAR_BOTTOM)
}

/// The mark over an empty chat's question.
pub const MARK: f32 = 32.;

/// An empty chat's question, under the mark.
pub fn launch_question(palette: Palette) -> Div {
    div()
        .mt(px(8.))
        .text_size(px(20.))
        .line_height(px(28.))
        .font_weight(FontWeight::NORMAL)
        .text_color(palette.foreground)
        .text_center()
        .child("What should we build?")
}

/// The mark and words an answer shows before its first text ([`motion::thinking`]). `id` names the answer.
pub fn thinking(id: usize, palette: Palette) -> impl IntoElement {
    div()
        .text_sm()
        .child(motion::thinking(format!("thinking-{id}"), id as u64, palette))
}

/// Grey lines where a session's messages will be, while they load.
pub fn loading(palette: Palette) -> impl IntoElement {
    let line = |width: f32| div().h(px(12.)).w(relative(width)).rounded(px(4.)).bg(palette.selected);
    v_flex()
        .gap(px(12.))
        .child(
            h_flex()
                .justify_end()
                .child(div().h(px(40.)).w(px(260.)).rounded(px(16.)).bg(palette.selected)),
        )
        .child(line(0.92))
        .child(line(0.84))
        .child(line(0.6))
        .with_animation(
            "loading",
            Animation::new(motion::PULSE)
                .repeat()
                .with_max_fps(motion::LOOP_FPS)
                .with_easing(pulsating_between(0.4, 0.9)),
            |column, delta| column.opacity(delta),
        )
}

/// One action under a message (Copy, Ask again): a small icon button. `name` is its tooltip and accessible name.
pub fn action_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: &'static str,
    palette: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(0.7))
        .tip_icon(name)
        .child(glyph(icon, palette.faint))
}

/// The arrow that brings the chat back to its end, while it is scrolled up. Add its click, then place it with
/// [`jump_row`].
pub fn jump_button(palette: Palette) -> Stateful<Div> {
    div()
        .id("jump-to-latest")
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.pop)
        .border_1()
        .border_color(palette.border)
        .shadow_md()
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(0.8))
        .child(glyph(IconName::ArrowDown, palette.foreground))
}

/// Where [`jump_button`] sits: centred over the foot of its area.
pub fn jump_row(button: impl IntoElement) -> Div {
    h_flex()
        .absolute()
        .bottom(px(12.))
        .left_0()
        .right_0()
        .justify_center()
        .child(button)
}

/// `element`, placed in the transcript area as if the area ended at the floating dock's top, `room` from its foot.
pub fn over_dock(room: Pixels, element: impl IntoElement) -> impl IntoElement {
    div().absolute().top_0().left_0().right_0().bottom(room).child(element)
}
