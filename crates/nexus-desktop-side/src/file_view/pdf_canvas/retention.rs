//! Size the page cache and order nearby requests from the last movement of the view.

/// Screens to draw on each side of the view. PROVISIONAL.
pub(super) const AHEAD_SCREENS: f32 = 1.;
/// Keep room for tall pages even when one page fills several screens. PROVISIONAL.
const MIN_PAGES: usize = 3;

pub(super) fn budget(view: (f32, f32), ratio: f32, page_bytes: usize) -> usize {
    let screen = view.0 * view.1 * ratio * ratio * 4.;
    let screens = (screen * (1. + 2. * AHEAD_SCREENS)) as usize;
    screens.max(MIN_PAGES.saturating_mul(page_bytes))
}

#[derive(Default)]
pub(super) struct Scroll {
    top: f32,
    last_scroll_dy: f32,
}

impl Scroll {
    /// Keep the direction across repaints while drawings arrive.
    pub(super) fn update(&mut self, top: f32) {
        if top != self.top {
            self.last_scroll_dy = top - self.top;
            self.top = top;
        }
    }

    pub(super) fn priority(&self, page: usize, visible: &std::ops::Range<usize>) -> u8 {
        if visible.contains(&page) {
            0
        } else if self.last_scroll_dy == 0. || (page < visible.start) == (self.last_scroll_dy < 0.) {
            1
        } else {
            2
        }
    }
}
