//! Where a new passage note's card goes: the spot near its passage that covers the least of the page's text. The card
//! keeps the offset it is given here from the passage's first line (`pdf_passages::card_at`), so it follows the passage
//! when the passage is found elsewhere; a card that already has an offset is never placed again.

/// The spots tried for a new card, in the order they win a tie. PROVISIONAL: change the order here.
pub(super) const CANDIDATES: [Spot; 4] = [Spot::OuterMargin, Spot::InnerMargin, Spot::Above, Spot::Below];

/// How far a card keeps from the passage's lines and the text's column, in points.
pub(super) const GAP: f32 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// Beside the passage's first line, in the margin on the page's outer side.
    OuterMargin,
    /// The same, on the inner side.
    InnerMargin,
    /// Just above the passage.
    Above,
    /// Just below the passage.
    Below,
}

/// What the placing needs, all in points from the page's top left.
pub(super) struct Around<'a> {
    /// The passage's first line `[left, top, right, bottom]`; the card's offset is from its top left.
    pub first: [f32; 4],
    /// The bottom of the passage's lines on this page.
    pub bottom: f32,
    /// The page's glyph boxes `[left, top, right, bottom]`.
    pub glyphs: &'a [[f32; 4]],
    /// The page's width and height.
    pub page: [f32; 2],
    /// Whether the page's outer margin is its right one (a book's left-hand pages).
    pub outer_right: bool,
}

/// The offset from `around.first`'s top left at which to put a card `card` big: the candidate (`CANDIDATES`) covering the
/// fewest glyphs, the earlier on a tie, each kept inside the page. A candidate that covers the passage's own lines (a
/// margin spot pushed back onto the text by a narrow margin) loses to any that does not.
pub(super) fn offset(around: &Around, card: [f32; 2]) -> [f32; 2] {
    let [left, top, ..] = around.first;
    let column = around.glyphs.iter().fold(None, |column: Option<(f32, f32)>, glyph| {
        Some(column.map_or((glyph[0], glyph[2]), |(l, r)| (l.min(glyph[0]), r.max(glyph[2]))))
    });
    let mut best: Option<((bool, usize), [f32; 2])> = None;
    for spot in CANDIDATES {
        let Some(at) = at(spot, around, column, card) else {
            continue;
        };
        let at = keep_inside(at, card, around.page);
        let score = (on_passage(at, card, around, column), covered(at, card, around.glyphs));
        if best.is_none_or(|(least, _)| score < least) {
            best = Some((score, at));
        }
    }
    let at = best.map_or([left, around.bottom + GAP], |(_, at)| at);
    [at[0] - left, at[1] - top]
}

/// The card's top left at `spot`, before it is kept inside the page; None for a margin with no text column to sit beside.
fn at(spot: Spot, around: &Around, column: Option<(f32, f32)>, card: [f32; 2]) -> Option<[f32; 2]> {
    let [left, top, ..] = around.first;
    let side = |right: bool| {
        let (l, r) = column?;
        Some([if right { r + GAP } else { l - GAP - card[0] }, top])
    };
    match spot {
        Spot::OuterMargin => side(around.outer_right),
        Spot::InnerMargin => side(!around.outer_right),
        Spot::Above => Some([left, top - GAP - card[1]]),
        Spot::Below => Some([left, around.bottom + GAP]),
    }
}

fn keep_inside([x, y]: [f32; 2], card: [f32; 2], page: [f32; 2]) -> [f32; 2] {
    [x.min(page[0] - card[0]).max(0.), y.min(page[1] - card[1]).max(0.)]
}

/// Whether the card at `at` overlaps the passage's lines: its first line from where the passage starts, and every line
/// under it down to `around.bottom` across the text's column.
fn on_passage(at: [f32; 2], card: [f32; 2], around: &Around, column: Option<(f32, f32)>) -> bool {
    let [left, top, right, first_bottom] = around.first;
    let (column_left, column_right) = column.unwrap_or((left, right));
    let overlaps = |[l, t, r, b]: [f32; 4]| l < at[0] + card[0] && r > at[0] && t < at[1] + card[1] && b > at[1];
    overlaps([left, top, right, first_bottom])
        || (around.bottom > first_bottom && overlaps([column_left, first_bottom, column_right, around.bottom]))
}

/// How many glyphs the card at `at` overlaps.
fn covered(at: [f32; 2], card: [f32; 2], glyphs: &[[f32; 4]]) -> usize {
    glyphs
        .iter()
        .filter(|g| g[0] < at[0] + card[0] && g[2] > at[0] && g[1] < at[1] + card[1] && g[3] > at[1])
        .count()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    /// Lines of ten glyphs, 12 points high every 16 points from `top`, 6 points wide each from `left`.
    fn text(left: f32, top: f32, lines: usize) -> Vec<[f32; 4]> {
        (0..lines)
            .flat_map(|line| {
                (0..10).map(move |n| {
                    let y = top + 16. * line as f32;
                    [left + 6. * n as f32, y, left + 6. * (n + 1) as f32, y + 12.]
                })
            })
            .collect()
    }

    /// The passage is line `row` of `glyphs` (a line of `text`).
    fn around(glyphs: &[[f32; 4]], page: [f32; 2], row: usize) -> Around<'_> {
        let (start, end) = (glyphs[row * 10], glyphs[row * 10 + 9]);
        let first = [start[0], start[1], end[2], start[3]];
        Around {
            first,
            bottom: first[3],
            glyphs,
            page,
            outer_right: false,
        }
    }

    fn card_at(around: &Around, card: [f32; 2]) -> ([f32; 2], usize) {
        let [x, y] = offset(around, card);
        let at = [around.first[0] + x, around.first[1] + y];
        (at, covered(at, card, around.glyphs))
    }

    #[test]
    fn on_a_page_with_wide_margins_the_card_goes_in_the_margin_and_covers_no_text() {
        // Text 60 points wide in the middle of a 400 point page: 170 points of margin each side, room for a card.
        let glyphs = text(170., 100., 6);
        let card = [100., 60.];
        let (at, covered) = card_at(&around(&glyphs, [400., 300.], 2), card);
        assert_eq!(covered, 0);
        assert!(at[0] + card[0] <= 170., "outer margin is the left one: {at:?}");
        assert_eq!(at[1], 132., "level with the passage's first line");
        // On a page whose outer margin is the right one, it goes there.
        let mut book = around(&glyphs, [400., 300.], 2);
        book.outer_right = true;
        let (at, covered) = card_at(&book, card);
        assert_eq!(covered, 0);
        assert!(at[0] >= 230., "{at:?}");
    }

    #[test]
    fn on_a_page_with_no_room_the_card_covers_the_fewest_glyphs() {
        // Text from edge to edge in four lines from y 100, on a page 60 wide: a card as wide as the page fits in no
        // margin. Beside the first line it covers two lines, below it two, but above it (the page is empty there)
        // none: that wins.
        let glyphs = text(0., 100., 4);
        let (card, page) = ([60., 30.], [60., 200.]);
        let around = around(&glyphs, page, 0);
        let (at, covered_by_pick) = card_at(&around, card);
        assert_eq!(covered_by_pick, 0);
        assert_eq!(at, [0., 64.]);
        let beside = keep_inside([-66., 100.], card, page);
        assert_eq!(
            covered(beside, card, &glyphs),
            20,
            "the margin would have covered two lines"
        );
        let below = keep_inside([0., 118.], card, page);
        assert_eq!(covered(below, card, &glyphs), 20, "below would have covered two lines");
    }

    #[test]
    fn a_margin_too_narrow_never_pushes_the_card_onto_its_own_passage() {
        // Text 60 points wide on a page 100 wide: a card 40 wide fits in neither margin. The passage is the last four
        // glyphs of a line, so the outer (right) margin spot, pushed back inside the page, lands on it; every spot
        // covers eight glyphs, and the tie would go to that one.
        let glyphs = text(20., 100., 8);
        let mut around = around(&glyphs, [100., 300.], 3);
        around.first[0] = glyphs[36][0];
        around.outer_right = true;
        let card = [40., 20.];
        let [x, y] = offset(&around, card);
        let at = [around.first[0] + x, around.first[1] + y];
        assert!(!on_passage(at, card, &around, Some((20., 80.))), "{at:?}");
        assert_eq!(covered(at, card, &glyphs), 8, "and still the fewest glyphs");
        let pushed = keep_inside([86., 148.], card, [100., 300.]);
        assert!(on_passage(pushed, card, &around, Some((20., 80.))));
        assert_eq!(covered(pushed, card, &glyphs), 8);
    }

    #[test]
    fn a_tie_goes_to_the_margin() {
        // An empty page of one line: every spot covers nothing; the outer margin wins.
        let glyphs = text(150., 100., 1);
        let (at, covered) = card_at(&around(&glyphs, [400., 300.], 0), [100., 60.]);
        assert_eq!(covered, 0);
        assert!(at[0] + 100. <= 150., "{at:?}");
    }

    #[test]
    fn the_card_stays_inside_the_page() {
        let glyphs = text(0., 0., 1);
        let (at, _) = card_at(&around(&glyphs, [60., 40.], 0), [100., 60.]);
        assert_eq!(at, [0., 0.]);
    }
}
