//! A text field's frame, for GPUI Kit's `Input` and `Textarea` drawn with `appearance(false)`.

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;
use crate::tokens::radius;

/// The frame around a text box: a hairline, 8 px of padding and 13 px text. The field inside draws its own caret.
///
/// No focus ring: a focused field shows its blinking caret and nothing else, as most apps do. Keep it that way, and
/// draw the field inside with `appearance(false)`, so GPUI Kit does not add its own focus edge either.
pub fn field(palette: Palette) -> Div {
    div()
        .p(px(8.))
        .rounded(px(radius::CONTROL))
        .border_1()
        .border_color(palette.border)
        .text_size(px(13.))
}
