//! Nexus's styled controls: a button, an icon button, a list row, a dialog and a text field's frame. Each one takes
//! its sizes from `tokens` and its colours from `palette`, and has its hover, press, keyboard focus and disabled
//! looks built in. A screen names the control and its variant and does not draw those states again.
//!
//! The builders follow GPUI Kit's headless controls (`gpui-base`): `disabled` and `selected` are states of the
//! control, and the app adds what the control does. `render(palette)` gives back the element, so a caller can still
//! add a tooltip (`tooltip::Tip`), a debug selector or a handler of its own.
//!
//! `buttons.rs` keeps its functions for the call sites that use them; they draw through this module.

mod button;
mod dialog;
mod fade;
mod field;
mod row;

pub use button::{Button, IconButton, IconSize, Variant};
pub use dialog::{DIALOG_WIDTH, dialog, dialog_head};
pub use field::field;
pub use row::Row;

use gpui_kit::prelude::*;
use gpui_kit::{BoxShadow, Div, Stateful, point, px};

use crate::palette::Palette;

/// A pressed control's opacity: the dip that shows the press landed. A disabled control has no pressed state.
pub const PRESSED: f32 = 0.8;

/// A disabled control's opacity: drawn, but it takes no pointer, no press and no keyboard focus.
pub const DISABLED: f32 = 0.5;

/// The keyboard focus ring (`--nx-focus-ring`): 2 px (`tokens::FOCUS_RING`) of `focus_ring`, the text ink, with no
/// blur. Shadows, so the control's layout does not move.
///
/// Outside the box, the ring sits 2 px off it (canon's `--nx-border-focus-gap`), with the window's `background` in the
/// gap: an ink ring flush on an ink fill (Primary) would only make the button look bigger. `inside` draws the ring
/// inside the box, with no gap, for a see-through control or a row that a card or a list clips.
pub fn focus_ring(palette: Palette, inside: bool) -> Vec<BoxShadow> {
    let ring = |color, spread: f32| BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: inside,
    };
    if inside {
        return vec![ring(palette.focus_ring, crate::tokens::FOCUS_RING)];
    }
    // Painted in order: the ring, then the gap over its inner half.
    vec![
        ring(palette.focus_ring, crate::tokens::FOCUS_RING * 2.),
        ring(palette.background, crate::tokens::FOCUS_RING),
    ]
}

/// A control that Tab reaches, with [`focus_ring`] while it has keyboard focus. GPUI turns Enter and Space on a
/// focused element into a click.
pub fn focusable(control: Stateful<Div>, palette: Palette, inside: bool) -> Stateful<Div> {
    control
        .tab_index(0)
        .focus_visible(move |style| style.shadow(focus_ring(palette, inside)))
}

#[cfg(test)]
#[path = "kit_tests.rs"]
mod tests;
