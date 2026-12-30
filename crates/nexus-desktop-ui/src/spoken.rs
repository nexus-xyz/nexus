//! Which of the person's messages were spoken in a voice call, and the "Spoken" label under them. A call's place
//! notes each spoken turn as it sends it; every thread that draws the person's messages asks. Kept for this run of the
//! app only, on the UI thread.

use std::cell::RefCell;
use std::collections::VecDeque;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;

/// How many spoken messages are remembered.
const KEPT: usize = 200;

thread_local! {
    static SPOKEN: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
}

/// The person spoke `text`, which goes in the thread as their message.
pub fn note_spoken(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    SPOKEN.with(|spoken| {
        let mut spoken = spoken.borrow_mut();
        spoken.push_back(text.to_string());
        while spoken.len() > KEPT {
            spoken.pop_front();
        }
    });
}

/// Whether the person's message `text` was spoken in a call of this run of the app.
pub fn was_spoken(text: &str) -> bool {
    let text = text.trim();
    SPOKEN.with(|spoken| spoken.borrow().iter().any(|said| said == text))
}

/// "Spoken" with a waveform, under a message the person said in a call.
pub fn spoken_label(palette: Palette) -> Div {
    h_flex()
        .gap(px(4.))
        .text_size(px(11.5))
        .text_color(palette.faint)
        .child(Icon::new(Lucide::AudioLines).size(px(12.)).text_color(palette.faint))
        .child("Spoken")
}

#[cfg(test)]
mod tests {
    use super::{KEPT, note_spoken, was_spoken};

    #[test]
    fn a_spoken_message_is_known_by_its_words_until_200_newer_ones_push_it_out() {
        note_spoken("  Run the tests.\n");
        note_spoken("   ");
        assert!(was_spoken("Run the tests."));
        assert!(!was_spoken("Run the tests again."));
        for n in 0..KEPT {
            note_spoken(&format!("turn {n}"));
        }
        assert!(!was_spoken("Run the tests."), "the oldest goes first");
        assert!(was_spoken("turn 0"));
    }
}
