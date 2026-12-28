//! Where notes lie on the desk beside the PDF's pages: the geometry alone, in the view's logical pixels (its top left
//! the view's, the toolbar included), so anything that parks a card on the desk places it the same way. A note lifted
//! off its page parks on the ground right of the pages shown when that ground is wide enough for a card (`Desk::has_room`),
//! stacked down a column from under the toolbar (`Desk::next_free`), and stays where it was put while the view zooms,
//! scrolls or changes layout (`Desk::keep` holds it on the ground). When the ground is too narrow (the pages fit the
//! view's width), the desk's notes wait in a pile at the view's bottom right, which opens into a column over the pages
//! (`pile_column`).
//!
//! A desk card is drawn at the page's scale held between `DESK_SCALE`'s bounds (`card_size`), so it reads at any zoom
//! and never covers the view.

use super::super::pdf_notes::DeskSpot;

/// The ground beside the pages a card parks on is at least the card's width and this much more: room for the flags at
/// the pages' edge and a margin. PROVISIONAL.
pub(super) const DESK_ROOM: f32 = 28.;
/// The column starts this far below the toolbar, and keeps cards this far apart and off the view's edges.
pub(super) const DESK_MARGIN: f32 = 16.;
/// Under a lifted card, its Put back pill: its height, and the gap above it.
pub(super) const PILL_HIGH: f32 = 28.;
pub(super) const PILL_GAP: f32 = 8.;
/// The desk's pile: its height, and how far it sits in from the view's bottom right.
pub(super) const PILE_HIGH: f32 = 32.;
pub(super) const PILE_INSET: f32 = 16.;
/// A desk card's scale, logical pixels per point: the page's, held between these. PROVISIONAL.
pub(super) const DESK_SCALE: (f32, f32) = (0.6, 1.);

/// The desk of a view: the view's size, where the room below the toolbar starts, and the right edge of the pages shown
/// (all in the view's logical pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Desk {
    pub(super) view: [f32; 2],
    pub(super) top: f32,
    pub(super) pages_right: f32,
}

impl Desk {
    /// The width of the ground right of the pages.
    pub(super) fn ground(&self) -> f32 {
        (self.view[0] - self.pages_right.max(0.)).max(0.)
    }

    /// Whether a card `wide` across parks on the ground beside the pages.
    pub(super) fn has_room(&self, wide: f32) -> bool {
        self.ground() >= wide + DESK_ROOM
    }

    /// The left of the column a card `wide` across parks in: the middle of the ground.
    pub(super) fn column(&self, wide: f32) -> f32 {
        self.pages_right.max(0.) + (self.ground() - wide) / 2.
    }

    /// The band a card's top may lie in: below the toolbar, and with `tall` (the card and what hangs under it) above the
    /// view's bottom.
    fn rows(&self, tall: f32) -> (f32, f32) {
        let first = self.top + DESK_MARGIN;
        (first, (self.view[1] - DESK_MARGIN - tall).max(first))
    }

    /// `at`, kept on the ground for a card `size` big with `below` hanging under it: whole beside the pages and below
    /// the toolbar. Where it was put stays put while the ground allows.
    pub(super) fn keep(&self, at: DeskSpot, size: [f32; 2], below: f32) -> DeskSpot {
        let half = DESK_ROOM / 2.;
        let least = self.pages_right.max(0.) + half;
        let most = (self.view[0] - size[0] - half).max(least);
        let (top, bottom) = self.rows(size[1] + below);
        DeskSpot {
            x: at.x.clamp(least, most),
            y: at.y.clamp(top, bottom),
        }
    }

    /// The first place down the column for a card `size` big with `below` under it, clear of the cards `taken` (each its
    /// place and its size with what hangs under it). With none clear, the place after the last.
    pub(super) fn next_free(&self, taken: &[(DeskSpot, [f32; 2])], size: [f32; 2], below: f32) -> DeskSpot {
        let x = self.column(size[0]);
        let tall = size[1] + below;
        let (top, bottom) = self.rows(tall);
        let mut tries: Vec<f32> = std::iter::once(top)
            .chain(taken.iter().map(|(at, size)| at.y + size[1] + DESK_MARGIN))
            .filter(|y| *y >= top)
            .collect();
        tries.sort_by(f32::total_cmp);
        let clear = |y: f32| {
            taken.iter().all(|(at, other)| {
                let across = x < at.x + other[0] && at.x < x + size[0];
                let down = y < at.y + other[1] + DESK_MARGIN && at.y < y + tall + DESK_MARGIN;
                !(across && down)
            })
        };
        let y = tries
            .iter()
            .copied()
            .find(|y| *y <= bottom && clear(*y))
            .or_else(|| tries.last().copied())
            .unwrap_or(top);
        DeskSpot { x, y }
    }
}

/// A desk card's scale at the page's scale `page_scale`.
pub(super) fn desk_scale(page_scale: f32) -> f32 {
    page_scale.clamp(DESK_SCALE.0, DESK_SCALE.1)
}

/// A card `points` big on the desk, at the page's scale `page_scale`: its size in logical pixels.
pub(super) fn card_size(points: [f32; 2], page_scale: f32) -> [f32; 2] {
    let scale = desk_scale(page_scale);
    points.map(|side| side * scale)
}

/// Where the open pile lays its cards (each its size with what hangs under it): a column down the view's right edge
/// from below the toolbar, over the pages. The pile itself sits `PILE_INSET` in from the view's bottom right,
/// `PILE_HIGH` tall.
pub(super) fn pile_column(desk: &Desk, cards: &[[f32; 2]]) -> Vec<DeskSpot> {
    let mut y = desk.top + DESK_MARGIN;
    cards
        .iter()
        .map(|size| {
            let at = DeskSpot {
                x: (desk.view[0] - DESK_MARGIN - size[0]).max(0.),
                y,
            };
            y += size[1] + DESK_MARGIN;
            at
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn desk(view: [f32; 2], pages_right: f32) -> Desk {
        Desk {
            view,
            top: 48.,
            pages_right,
        }
    }

    #[test]
    fn a_narrow_ground_beside_the_pages_has_no_room_and_a_wide_one_does() {
        let card = card_size([150., 96.], 1.)[0];
        // Fit width in a narrow pane: the pages leave a few pixels each side.
        assert!(!desk([380., 700.], 372.).has_room(card));
        assert!(!desk([720., 700.], 712.).has_room(card));
        // A book at 58% in a wide window, a column at 100% in a wide one.
        assert!(desk([1440., 900.], 1440. - 365.).has_room(card_size([150., 96.], 0.58)[0]));
        assert!(desk([1200., 900.], 1200. - 294.).has_room(card));
        // Just enough: the card and the room.
        assert!(desk([400., 700.], 400. - 150. - DESK_ROOM).has_room(150.));
        assert!(!desk([400., 700.], 400. - 150. - DESK_ROOM + 1.).has_room(150.));
    }

    #[test]
    fn desk_cards_take_the_pages_scale_within_bounds() {
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        assert!(near(card_size([150., 100.], 0.8), [120., 80.]));
        assert!(
            near(card_size([150., 100.], 0.2), [90., 60.]),
            "never smaller than the least"
        );
        assert!(
            near(card_size([150., 100.], 4.), [150., 100.]),
            "never larger than the page's points"
        );
    }

    #[test]
    fn cards_park_down_a_column_in_the_middle_of_the_ground_clear_of_each_other() {
        let desk = desk([1200., 800.], 900.);
        let size = [120., 80.];
        let below = PILL_GAP + PILL_HIGH;
        let first = desk.next_free(&[], size, below);
        assert_eq!(first, DeskSpot { x: 990., y: 64. });
        let second = desk.next_free(&[(first, [120., 80. + below])], size, below);
        assert_eq!(second.x, 990.);
        assert_eq!(
            second.y,
            64. + 80. + below + DESK_MARGIN,
            "below the first and its pill"
        );
        // A gap left by a card put back is taken again.
        let third = desk.next_free(&[(second, [120., 80. + below])], size, below);
        assert_eq!(third, first);
    }

    #[test]
    fn a_desk_spot_stays_where_it_was_put_while_the_ground_holds_it() {
        let wide = desk([1200., 800.], 900.);
        let at = DeskSpot { x: 1000., y: 200. };
        assert_eq!(wide.keep(at, [120., 80.], 36.), at);
        // The pages grow (zoomed in): the card keeps to the ground, whole.
        let zoomed = desk([1200., 800.], 1020.);
        assert_eq!(
            zoomed.keep(at, [120., 80.], 36.),
            DeskSpot {
                x: 1020. + DESK_ROOM / 2.,
                y: 200.
            }
        );
        // Off the view's bottom, or under the toolbar: back in.
        let low = wide.keep(DeskSpot { x: 1000., y: 790. }, [120., 80.], 36.);
        assert_eq!(low.y, 800. - DESK_MARGIN - 116.);
        let high = wide.keep(DeskSpot { x: 1000., y: 0. }, [120., 80.], 36.);
        assert_eq!(high.y, 48. + DESK_MARGIN);
    }

    #[test]
    fn the_pile_opens_into_a_column_down_the_views_right_edge_over_the_pages() {
        let desk = desk([720., 600.], 712.);
        let column = pile_column(&desk, &[[90., 96.], [120., 60.]]);
        assert_eq!(column[0], DeskSpot { x: 614., y: 64. });
        assert_eq!(
            column[1],
            DeskSpot {
                x: 584.,
                y: 64. + 96. + DESK_MARGIN
            }
        );
    }
}
