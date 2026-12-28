//! What a session asks the person, and the cards that take the answer: a permission ([`permission`], with the requests
//! that wait in [`queue`] and its keys in [`keys`]), questions ([`question`]) and a plan ([`plan`]).
//!
//! The cards hold no state and send nothing: an app gives them what to show and does what a click says. Desktop's
//! session page and the browser app draw them.

pub mod keys;
pub mod permission;
pub mod plan;
pub mod preview;
pub mod question;
pub mod queue;
pub mod words;

use gpui_kit::prelude::*;
use gpui_kit::{Div, px};
use nexus_desktop_command_tray::CARD_MIN;

/// A card no taller than `room`: what scrolls in it gives way, and its answers stay in view. In less room than any card
/// fits, it keeps its height and the dock scrolls it.
fn fitted(card: Div, room: f32) -> Div {
    card.when(room >= CARD_MIN, |card| card.max_h(px(room)))
}
