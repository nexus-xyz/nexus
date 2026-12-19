//! The kit's one link to `motion` for hover and press: a control's `.hover()` and `.active()` styles fade
//! (`motion::HoverFade`) instead of switching, so a pointer that crosses a list does not flash each row, and a press
//! dips rather than blinks. Change this function and every kit control follows.

use gpui_kit::{Div, Stateful};

use crate::motion::HoverFade as _;

/// `control`'s hover, press and focus styles fade in quickly and out a little slower. Declare the styles on the
/// control as usual (`.hover(|style| style.bg(..))`); this only times them. The fill fades on the control itself, so
/// a fill over a fill (Secondary's) fades too.
pub(super) fn fades(control: Stateful<Div>) -> Stateful<Div> {
    control.hover_fade()
}
