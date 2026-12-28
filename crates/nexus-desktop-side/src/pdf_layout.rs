//! Where a PDF's pages sit on the reader's canvas: a column of pages, or a book's two-page rows, each centred, with gaps between rows. Page sizes come from the document
//! before any page draws, so the whole document lays out at once and only the pages near the view draw. Positions are
//! in logical pixels from the canvas's top left; points are PDF points from a page's top left. Zoom keeps a document
//! point under the pointer by locating it before the change and placing it after.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// Space between rows of pages, and around the document.
pub const GAP: f32 = 8.;
/// Zoom steps, as logical pixels per point (1 is actual size): Cmd + and Cmd − move to the next one.
pub const STEPS: [f32; 15] = [
    0.25, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4., 8.,
];
pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 8.;

/// A place in the document that holds at any zoom and layout: a file page (from 1), and how far down it the reading
/// line sits, as a share of the page's height (0 to 1). The reading line is `GAP` below the view's top, where a page
/// brought to the top starts, so a page's top is 0 and a spot taken and shown again lands on the same line. In a book
/// the page also says which side of its spread the reader was on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub page: usize,
    pub down: f32,
}

impl Spot {
    /// The top of page `page` (from 1).
    pub fn top(page: usize) -> Self {
        Self { page, down: 0. }
    }
}

/// How the pages are zoomed: to fit the view's width (the default) or the whole page, or at a scale the person chose
/// (logical pixels per point).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zoom {
    #[default]
    FitWidth,
    FitPage,
    Scale(f32),
}

impl Zoom {
    /// The scale that shows pages of `sizes` (a book's as spreads) in a view of `view` size. Fit page fits the largest
    /// page whole, so the scale holds while scrolling through pages of other sizes.
    pub fn scale(self, sizes: &[(f32, f32)], book: bool, view: (f32, f32)) -> f32 {
        match self.valid() {
            Zoom::FitWidth => fit_width(sizes, book, view.0),
            Zoom::FitPage => {
                let largest = sizes
                    .iter()
                    .fold((1f32, 1f32), |(wide, tall), page| (wide.max(page.0), tall.max(page.1)));
                fit_page(&[largest], 0, book, view)
            }
            Zoom::Scale(scale) => scale,
        }
    }

    /// A scale kept within the zoom's range; one that is not a number fits the width.
    pub fn valid(self) -> Self {
        match self {
            Zoom::Scale(scale) if !scale.is_finite() || scale <= 0. => Zoom::FitWidth,
            Zoom::Scale(scale) => Zoom::Scale(scale.clamp(MIN_SCALE, MAX_SCALE)),
            fit => fit,
        }
    }
}

/// The document laid out at one scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub scale: f32,
    /// Each page's box `[left, top, right, bottom]`, in document order.
    pub pages: Vec<[f32; 4]>,
    /// Each row's first page and its top and bottom.
    rows: Vec<(usize, f32, f32)>,
    /// The canvas: at least as wide as asked, so narrow pages centre in the view.
    pub width: f32,
    pub height: f32,
    /// What lies over the top of the view (the reader's toolbar), in logical pixels: the pages start below it at the
    /// top of the canvas, and the reading line sits `GAP` below it.
    pub inset: f32,
}

impl Layout {
    /// Lay out pages of `sizes` (points) at `scale`: one per row, or with `book` page 1 alone on the right and then
    /// each even page beside the odd one after it, the spine at the canvas's centre. `min_width` is the view's width.
    pub fn new(sizes: &[(f32, f32)], scale: f32, book: bool, min_width: f32) -> Self {
        let rows: Vec<Range<usize>> = if book {
            let mut rows = Vec::new();
            if !sizes.is_empty() {
                rows.push(0..1);
            }
            let mut first = 1;
            while first < sizes.len() {
                rows.push(first..(first + 2).min(sizes.len()));
                first += 2;
            }
            rows
        } else {
            (0..sizes.len()).map(|n| n..n + 1).collect()
        };
        let size = |n: usize| (sizes[n].0 * scale, sizes[n].1 * scale);
        // In a book even pages sit left of the spine and odd pages right; each side is as wide as its widest page,
        // so the spine stays put.
        let on_left = |n: usize| book && (n + 1).is_multiple_of(2);
        let side = |left: bool| {
            (0..sizes.len())
                .filter(|&n| on_left(n) == left)
                .map(|n| size(n).0)
                .fold(0f32, f32::max)
        };
        let (left_side, right_side) = (side(true), side(false));
        let width = (left_side + right_side + 2. * GAP).max(min_width);
        let spine = if book {
            (width - left_side - right_side) / 2. + left_side
        } else {
            width / 2.
        };
        let mut pages = vec![[0f32; 4]; sizes.len()];
        let mut placed_rows = Vec::with_capacity(rows.len());
        let mut top = GAP;
        for row in rows {
            let high = row.clone().map(|n| size(n).1).fold(0f32, f32::max);
            for n in row.clone() {
                let (wide, tall) = size(n);
                let left = match (book, on_left(n)) {
                    (false, _) => spine - wide / 2.,
                    (true, true) => spine - wide,
                    (true, false) => spine,
                };
                pages[n] = [left, top, left + wide, top + tall];
            }
            placed_rows.push((row.start, top, top + high));
            top += high + GAP;
        }
        Self {
            scale,
            pages,
            rows: placed_rows,
            width,
            height: top,
            inset: 0.,
        }
    }

    /// The same layout under a strip `inset` tall over the top of the view: every page moves down by it, so the first
    /// page shows whole below the strip at the top, and every spot shown lands below it.
    pub fn below(mut self, inset: f32) -> Self {
        let shift = inset - self.inset;
        for page in &mut self.pages {
            page[1] += shift;
            page[3] += shift;
        }
        for row in &mut self.rows {
            row.1 += shift;
            row.2 += shift;
        }
        self.height += shift;
        self.inset = inset;
        self
    }

    /// The pages whose rows meet the band from `top` to `bottom`.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        let first_row = self.rows.partition_point(|&(_, _, row_bottom)| row_bottom < top);
        let end_row = self.rows.partition_point(|&(_, row_top, _)| row_top <= bottom);
        if first_row >= end_row {
            return 0..0;
        }
        let start = self.rows[first_row].0;
        let end = self.rows.get(end_row).map_or(self.pages.len(), |row| row.0);
        start..end
    }

    /// The page most of the band from `top` to `bottom` shows: the indicator's page.
    /// When both pages of a spread are equally visible, keep the one the reader asked for.
    pub fn most_visible(&self, top: f32, bottom: f32, current: usize) -> usize {
        self.visible(top, bottom)
            .max_by(|a, b| {
                let shown = |n: usize| (self.pages[n][3].min(bottom) - self.pages[n][1].max(top)).max(0.);
                shown(*a)
                    .total_cmp(&shown(*b))
                    .then_with(|| (*a == current).cmp(&(*b == current)))
                    .then(b.cmp(a))
            })
            .unwrap_or(0)
    }

    /// The canvas point `(x, y)` as a page and a point on it (points from its top left), taking the nearest page.
    pub fn locate(&self, x: f32, y: f32) -> (usize, f32, f32) {
        let row = self
            .rows
            .partition_point(|&(_, _, bottom)| bottom + GAP / 2. < y)
            .min(self.rows.len() - 1);
        let first = self.rows[row].0;
        let end = self.rows.get(row + 1).map_or(self.pages.len(), |next| next.0);
        let page = (first..end)
            .min_by(|a, b| {
                let off = |n: usize| (self.pages[n][0] - x).max(x - self.pages[n][2]).max(0.);
                off(*a).total_cmp(&off(*b))
            })
            .unwrap_or(first);
        let [left, top, ..] = self.pages[page];
        (page, (x - left) / self.scale, (y - top) / self.scale)
    }

    /// Where point `(x, y)` of page `page` sits on the canvas.
    pub fn place(&self, page: usize, x: f32, y: f32) -> (f32, f32) {
        let [left, top, ..] = self.pages[page.min(self.pages.len().saturating_sub(1))];
        (left + x * self.scale, top + y * self.scale)
    }

    /// The spot a view of `view` size scrolled to `scroll` shows: the reading line, on the page under it (the next one
    /// down when it falls in a gap). In a spread the side is the page the view shows most below the inset (`current`,
    /// from 0, when two show as much), else the one nearer the view's middle.
    pub fn spot(&self, scroll: (f32, f32), view: (f32, f32), current: usize) -> Spot {
        if self.pages.is_empty() {
            return Spot::top(1);
        }
        let line = scroll.1 + self.inset + GAP;
        let row = self
            .rows
            .partition_point(|&(_, _, bottom)| bottom <= line)
            .min(self.rows.len() - 1);
        let row = self.rows[row].0..self.rows.get(row + 1).map_or(self.pages.len(), |next| next.0);
        let shown = self.most_visible(scroll.1 + self.inset, scroll.1 + view.1, current);
        let middle = scroll.0 + view.0 / 2.;
        let page = if row.contains(&shown) {
            shown
        } else {
            let first = row.start;
            row.min_by(|a, b| {
                let off = |n: usize| (self.pages[n][0] - middle).max(middle - self.pages[n][2]).max(0.);
                off(*a).total_cmp(&off(*b))
            })
            .unwrap_or(first)
        };
        let [_, top, _, bottom] = self.pages[page];
        Spot {
            page: page + 1,
            down: ((line - top) / (bottom - top).max(1.)).clamp(0., 1.),
        }
    }

    /// The scroll offset that shows `spot` in a view of `view` size scrolled to `scroll`: its line at the reading line,
    /// below the inset, and across, its page in view (a book zoomed past its spread's width shows the side the spot is
    /// on). Across stays where it is when the page already shows whole or fills the view.
    pub fn scroll_for(&self, spot: Spot, scroll: (f32, f32), view: (f32, f32)) -> (f32, f32) {
        if self.pages.is_empty() {
            return (0., 0.);
        }
        let [left, top, right, bottom] = self.pages[spot.page.clamp(1, self.pages.len()) - 1];
        let shown = left >= scroll.0 && right <= scroll.0 + view.0;
        let fills = left <= scroll.0 && right >= scroll.0 + view.0;
        let x = if shown || fills {
            scroll.0
        } else if right - left <= view.0 {
            (left + right - view.0) / 2.
        } else {
            left - GAP
        };
        (
            x.clamp(0., (self.width - view.0).max(0.)),
            (top + spot.down * (bottom - top) - GAP - self.inset).max(0.),
        )
    }
}

/// The scroll offset that keeps what was under `anchor` (a point in the view) under it after re-laying out from `from`
/// to `to`, the view scrolled to `scroll` before; kept within the canvas for a view of `view` size.
pub fn anchored(from: &Layout, to: &Layout, scroll: (f32, f32), anchor: (f32, f32), view: (f32, f32)) -> (f32, f32) {
    if from.pages.is_empty() || to.pages.is_empty() {
        return (0., 0.);
    }
    let (page, x, y) = from.locate(scroll.0 + anchor.0, scroll.1 + anchor.1);
    let (to_x, to_y) = to.place(page, x, y);
    (
        (to_x - anchor.0).clamp(0., (to.width - view.0).max(0.)),
        (to_y - anchor.1).clamp(0., (to.height - view.1).max(0.)),
    )
}

/// How near the view's top or bottom a drag starts to scroll it, and the most it scrolls a tick.
pub const EDGE: f32 = 24.;
pub const EDGE_SPEED: f32 = 40.;

/// How far a drag at `y` scrolls a view from `top` to `bottom` each tick: up within `EDGE` of its top or above it, down
/// within `EDGE` of its bottom or below it, faster the further in or out, else not at all.
pub fn edge_scroll(y: f32, top: f32, bottom: f32) -> f32 {
    let into = if y < top + EDGE {
        y - (top + EDGE)
    } else if y > bottom - EDGE {
        y - (bottom - EDGE)
    } else {
        return 0.;
    };
    into.signum() * (into.abs() / 2. + 2.).min(EDGE_SPEED)
}

/// The next zoom step up (`up`) or down from `scale`.
pub fn step(scale: f32, up: bool) -> f32 {
    let next = if up {
        STEPS.iter().copied().find(|step| *step > scale * 1.01)
    } else {
        STEPS.iter().rev().copied().find(|step| *step < scale / 1.01)
    };
    next.unwrap_or(scale).clamp(MIN_SCALE, MAX_SCALE)
}

/// The scale that fits the widest page (or a book's widest spread) in a view `view_width` wide.
pub fn fit_width(sizes: &[(f32, f32)], book: bool, view_width: f32) -> f32 {
    let widest = sizes.iter().map(|page| page.0).fold(1f32, f32::max) * if book { 2. } else { 1. };
    ((view_width - 2. * GAP) / widest).clamp(MIN_SCALE, MAX_SCALE)
}

/// The scale that fits page `page` whole (or its spread) in a view of `view` size.
pub fn fit_page(sizes: &[(f32, f32)], page: usize, book: bool, view: (f32, f32)) -> f32 {
    let Some(&(wide, tall)) = sizes.get(page) else {
        return 1.;
    };
    let wide = wide * if book { 2. } else { 1. };
    ((view.0 - 2. * GAP) / wide)
        .min((view.1 - 2. * GAP) / tall)
        .clamp(MIN_SCALE, MAX_SCALE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: (f32, f32) = (612., 792.);

    #[test]
    fn a_drag_held_at_the_views_edge_scrolls_toward_it_faster_the_further_out() {
        // A view from 100 to 700 down the window.
        assert_eq!(edge_scroll(400., 100., 700.), 0., "in the middle: still");
        assert!(edge_scroll(690., 100., 700.) > 0., "near the bottom: down");
        assert!(edge_scroll(110., 100., 700.) < 0., "near the top: up");
        assert!(edge_scroll(800., 100., 700.) > edge_scroll(690., 100., 700.));
        assert_eq!(edge_scroll(5000., 100., 700.), EDGE_SPEED, "never past the most");
    }

    #[test]
    fn a_jump_to_the_right_page_of_a_spread_keeps_its_indicator_until_the_next_spread() {
        let book = Layout::new(&[LETTER; 5], 1., true, 1300.);
        assert_eq!(book.most_visible(810., 1500., 2), 2);
        assert_eq!(book.most_visible(1610., 2300., 2), 3);
    }

    #[test]
    fn a_column_stacks_pages_centred_with_gaps_and_finds_the_pages_in_view() {
        let layout = Layout::new(&[LETTER; 5], 0.5, false, 400.);
        assert_eq!(layout.width, 400.);
        assert_eq!(layout.pages[0], [47., 8., 353., 404.]);
        assert_eq!(layout.pages[1][1], 404. + GAP);
        assert_eq!(layout.height, 8. + 5. * (396. + 8.));
        assert_eq!(layout.visible(0., 300.), 0..1);
        assert_eq!(layout.visible(390., 420.), 0..2);
        assert_eq!(layout.visible(5000., 6000.), 0..0);
        assert_eq!(layout.most_visible(300., 700., 0), 1);
    }

    #[test]
    fn a_book_puts_page_one_alone_on_the_right_then_even_left_and_odd_right_about_the_spine() {
        let layout = Layout::new(&[LETTER; 4], 0.5, true, 0.);
        let spine = layout.width / 2.;
        assert_eq!(layout.pages[0][0], spine, "page 1 starts at the spine");
        assert_eq!(layout.pages[1][2], spine, "page 2 ends at the spine");
        assert_eq!(layout.pages[2][0], spine, "page 3 starts at the spine");
        assert_eq!(layout.pages[1][1], layout.pages[2][1], "a spread shares its top");
        assert_eq!(layout.pages[3][2], spine, "page 4 alone on the left");
        assert_eq!(layout.visible(450., 460.), 1..3);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let sizes = [LETTER; 20];
        let from = Layout::new(&sizes, 1., false, 700.);
        let to = Layout::new(&sizes, 2.5, false, 700.);
        let (scroll, anchor, view) = ((0., 5000.), (300., 200.), (700., 900.));
        let before = from.locate(scroll.0 + anchor.0, scroll.1 + anchor.1);
        let after_scroll = anchored(&from, &to, scroll, anchor, view);
        let after = to.locate(after_scroll.0 + anchor.0, after_scroll.1 + anchor.1);
        assert_eq!(before.0, after.0, "the same page");
        assert!((before.1 - after.1).abs() * to.scale <= 1. && (before.2 - after.2).abs() * to.scale <= 1.);
    }

    #[test]
    fn a_spot_comes_back_to_the_same_line_of_its_page_at_another_zoom_and_layout() {
        let sizes = [LETTER; 20];
        let view = (700., 900.);
        let column = Layout::new(&sizes, 1., false, view.0);
        // A third of the way down page 7 (from 1).
        let scroll = (0., column.pages[6][1] + 792. / 3. - GAP);
        let spot = column.spot(scroll, view, 6);
        assert_eq!(spot.page, 7);
        assert!((spot.down - 1. / 3.).abs() < 1e-4, "{spot:?}");
        assert_eq!(
            column.scroll_for(spot, (0., 0.), view),
            scroll,
            "shown again where it was taken"
        );
        for to in [
            Layout::new(&sizes, 2.5, false, view.0),
            Layout::new(&sizes, 0.5, true, view.0),
            Layout::new(&sizes, 2.5, true, view.0),
        ] {
            // The same line of page 7 sits on the reading line.
            let back = to.scroll_for(spot, (0., 0.), view);
            let (page, _, y) = to.locate(to.pages[6][0] + 1., back.1 + GAP);
            assert_eq!(page, 6, "at {} {:?}", to.scale, to.pages[6]);
            assert!((y - 792. / 3.).abs() * to.scale < 1., "{y} on page 7 at {}", to.scale);
        }
        let zoomed = Layout::new(&sizes, 2.5, false, view.0);
        let again = zoomed.spot(zoomed.scroll_for(spot, (0., 0.), view), view, 0);
        assert_eq!(again.page, 7);
        assert!(
            (again.down - spot.down).abs() < 1e-4,
            "and reads back the same: {again:?}"
        );
    }

    #[test]
    fn a_spot_on_the_left_page_of_a_zoomed_spread_brings_that_side_into_view() {
        let sizes = [LETTER; 6];
        let view = (700., 900.);
        let book = Layout::new(&sizes, 2., true, view.0);
        // Scrolled across to the right page of the spread of pages 2 and 3.
        let right = (book.pages[2][0] - GAP, book.pages[2][1]);
        let left = book.scroll_for(Spot::top(2), right, view);
        assert!(left.0 <= book.pages[1][0], "page 2's left edge shows: {left:?}");
        assert_eq!(left.1, book.pages[1][1] - GAP);
        // Already across on the right page, a spot on it leaves the view where it is.
        assert_eq!(book.scroll_for(Spot::top(3), right, view).0, right.0);
    }

    #[test]
    fn a_spot_read_on_the_page_above_the_one_shown_most_keeps_its_line_in_a_book() {
        let sizes = [LETTER; 20];
        let view = (700., 900.);
        let column = Layout::new(&sizes, 1., false, view.0);
        // The reading line near the bottom of page 6, so page 7 fills most of the view.
        let scroll = (0., column.pages[5][1] + 700. - GAP);
        assert_eq!(column.most_visible(scroll.1, scroll.1 + view.1, 0), 6);
        let spot = column.spot(scroll, view, 6);
        assert_eq!(spot.page, 6, "the page under the reading line");
        assert!((spot.down - 700. / 792.).abs() < 1e-4, "{spot:?}");
        for to in [
            Layout::new(&sizes, 0.5, true, view.0),
            Layout::new(&sizes, 1.5, true, view.0),
        ] {
            let back = to.scroll_for(spot, (0., 0.), view);
            let (page, _, y) = to.locate(to.pages[5][0] + 1., back.1 + GAP);
            assert_eq!(page, 5, "at {}", to.scale);
            assert!((y - 700.).abs() * to.scale < 1., "{y} on page 6 at {}", to.scale);
            let again = to.spot(back, view, 5);
            assert_eq!(again.page, 6);
            assert!((again.down - spot.down).abs() < 1e-4, "{again:?}");
        }
        // In a gap between pages the line belongs to the page below, at its top.
        let gap = (0., column.pages[6][1] - GAP / 2. - GAP);
        assert_eq!(column.spot(gap, view, 6), Spot::top(7));
    }

    #[test]
    fn under_a_toolbar_the_first_page_starts_below_it_and_every_spot_lands_below_it() {
        let sizes = [LETTER; 20];
        let view = (700., 900.);
        let inset = 36.;
        for book in [false, true] {
            let plain = Layout::new(&sizes, 1., book, view.0);
            let under = Layout::new(&sizes, 1., book, view.0).below(inset);
            assert_eq!(
                under.pages[0][1],
                inset + GAP,
                "page 1 whole below the strip at the top"
            );
            assert_eq!(under.height, plain.height + inset);
            assert_eq!(
                under.spot((0., 0.), view, 0),
                Spot::top(1),
                "scrolled to the top: page 1's top"
            );
            assert_eq!(under.scroll_for(Spot::top(1), (0., 0.), view).1, 0.);
            // A spot a third of the way down page 12 lands GAP below the strip, and reads back the same.
            let spot = Spot {
                page: 12,
                down: 1. / 3.,
            };
            let scroll = under.scroll_for(spot, (0., 0.), view);
            let (page, _, y) = under.locate(under.pages[11][0] + 1., scroll.1 + inset + GAP);
            assert_eq!(page, 11);
            assert!((y - 792. / 3.).abs() < 1., "{y}");
            let again = under.spot(scroll, view, 11);
            assert_eq!(again.page, 12);
            assert!((again.down - spot.down).abs() < 1e-4, "{again:?}");
            // The same spot sits at the same line of the view as without the strip, moved down by it.
            assert_eq!(scroll.1, plain.scroll_for(spot, (0., 0.), view).1);
        }
        // Moved under a strip twice, it moves once.
        let twice = Layout::new(&sizes, 1., false, view.0).below(inset).below(inset);
        assert_eq!(twice.pages[0][1], inset + GAP);
    }

    #[test]
    fn fit_page_below_a_toolbar_fits_the_page_in_the_room_under_it() {
        let view = (2000., 844.);
        let inset = 36.;
        let scale = Zoom::FitPage.scale(&[LETTER], false, (view.0, view.1 - inset));
        let under = Layout::new(&[LETTER], scale, false, view.0).below(inset);
        let [_, top, _, bottom] = under.pages[0];
        assert!(
            top >= inset && bottom <= view.1 - GAP + 0.01,
            "{top}..{bottom} in a {} view",
            view.1
        );
        assert_eq!(scale, 1.);
    }

    #[test]
    fn fit_page_shows_the_largest_page_whole_and_a_damaged_scale_fits_the_width() {
        let sizes = [LETTER, (612., 1008.)];
        let view = (1000., 1024.);
        assert_eq!(Zoom::FitPage.scale(&sizes, false, view), 1.);
        assert_eq!(
            Zoom::FitWidth.scale(&sizes, false, view),
            fit_width(&sizes, false, view.0)
        );
        assert_eq!(Zoom::Scale(1.5).scale(&sizes, true, view), 1.5);
        assert_eq!(Zoom::Scale(80.).valid(), Zoom::Scale(MAX_SCALE));
        assert_eq!(Zoom::Scale(f32::NAN).valid(), Zoom::FitWidth);
        assert_eq!(Zoom::Scale(-1.).valid(), Zoom::FitWidth);
    }

    #[test]
    fn zoom_steps_walk_the_ladder_and_fits_fill_the_view() {
        assert_eq!(step(1., true), 1.1);
        assert_eq!(step(1., false), 0.9);
        assert_eq!(step(1.03, true), 1.1);
        assert_eq!(step(8., true), 8.);
        assert_eq!(step(0.25, false), 0.25);
        assert_eq!(fit_width(&[LETTER], false, 628.), 1.);
        assert_eq!(fit_page(&[LETTER], 0, false, (2000., 808.)), 1.);
    }
}
