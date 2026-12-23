//! The open chat's messages as a list that lays out only the ones on screen, as Desktop's transcript does
//! (`workspace/transcript.rs`, `ChatList`). It follows the end while the end shows. A person who scrolled up keeps
//! their place while an answer grows, and the list follows again once they scroll back to the end.

use gpui_kit::{FollowMode, ListAlignment, ListOffset, ListState, Pixels, SharedString, px};

/// How far past the visible part messages are laid out, so a scroll does not show them pop in. Desktop's value.
const OVERDRAW: Pixels = px(800.);

/// A key that scrolls the transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    PageUp,
    PageDown,
    Start,
    End,
}

impl Move {
    /// `key` as GPUI names it.
    pub fn of(key: &str) -> Option<Move> {
        match key {
            "pageup" => Some(Move::PageUp),
            "pagedown" => Some(Move::PageDown),
            "home" => Some(Move::Start),
            "end" => Some(Move::End),
            _ => None,
        }
    }

    /// Scrolls `list`, which follows its end once it shows.
    pub fn scroll(self, list: &ListState) {
        // A page keeps a little of the one before it, as browsers do. The list has measured no further than `OVERDRAW`.
        let page = (list.viewport_bounds().size.height * 0.9).min(OVERDRAW);
        match self {
            Move::PageUp => list.scroll_by(-page),
            Move::PageDown => list.scroll_by(page),
            Move::Start => list.scroll_to(ListOffset::default()),
            Move::End => list.set_follow_mode(FollowMode::Tail),
        }
    }
}

/// One item per message, then the tail: the loading lines, a failure, and the room for the composer over it.
pub struct Transcript {
    pub list: ListState,
    /// How many fallback fonts the messages were measured with (`fonts::loaded`).
    fonts: usize,
    /// What the tail showed when it was measured: the loading lines, and the failure.
    tail: (bool, Option<SharedString>),
}

impl Transcript {
    pub fn new() -> Transcript {
        let list = ListState::new(1, ListAlignment::Top, OVERDRAW);
        list.set_follow_mode(FollowMode::Tail);
        Transcript {
            list,
            fonts: 0,
            tail: (false, None),
        }
    }

    /// Another chat, or another reading of this one, with `rows` messages: at its end.
    pub fn show(&self, rows: usize) {
        self.list.reset(rows + 1);
        self.to_end();
    }

    /// The transcript has `rows` rows now, and none before row `first` changed. Those are not measured again.
    pub fn changed(&self, first: usize, rows: usize) {
        let known = self.list.item_count() - 1;
        // The row before a new one can give up its place as the last one.
        let first = first.min(known).min(rows).saturating_sub(usize::from(known != rows));
        if known == rows {
            self.list.remeasure_items(first..rows + 1);
        } else {
            self.list.splice(first..known + 1, rows + 1 - first);
        }
    }

    /// Before a frame: measures again what changed since the last one. A new fallback font can change any message.
    pub fn settle(&mut self, fonts: usize, loading: bool, error: &Option<SharedString>) {
        if self.fonts != fonts {
            self.fonts = fonts;
            self.list.remeasure();
        }
        if self.tail.0 != loading || self.tail.1 != *error {
            self.tail = (loading, error.clone());
            self.tail_changed();
        }
    }

    /// The tail's height changed: the composer over it grew, for one.
    pub fn tail_changed(&self) {
        let rows = self.list.item_count();
        self.list.remeasure_items(rows - 1..rows);
    }

    pub fn to_end(&self) {
        self.list.set_follow_mode(FollowMode::Tail);
    }

    /// Whether the person scrolled up from the end.
    pub fn is_away(&self) -> bool {
        !self.list.is_following_tail()
    }

    pub fn scroll(&self, key: Move) {
        key.scroll(&self.list);
    }
}
