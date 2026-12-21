//! One chat message as the transcript draws it: the person's question in its bubble (`.msg-user`), and an answer as
//! Markdown (`.prose`, `prose.rs`). Desktop's chat (`workspace/transcript.rs`) and the browser app (`apps/web`) both
//! draw messages through these, so they look the same in both.

use gpui_kit::component::text::TextView;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;
use crate::prose::prose;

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
