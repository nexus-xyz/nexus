//! The PDF reader's link preview: resting the pointer on a link shows where it goes in a popover beside it. A link to a
//! page shows a band of that page from where the link lands, across the page's text and tall enough for a few lines
//! of equations, under the page's printed label; a link that lands on a figure's caption (LaTeX puts a figure's
//! anchor there) shows a taller band with the figure above its caption. A web or mail link shows its address. The
//! canvas asks for the page and draws the popover (`file_view/pdf_canvas.rs`); here is what it shows and where it goes.

use crate::pdf::PageGlyph;

/// How much of its page's height a preview shows, at the page's full width: a few lines of equations, a table; and
/// for a figure's caption, the figure above it too.
const BAND: f32 = 0.4;
const FIGURE_BAND: f32 = 0.6;

/// How far down a figure's band its caption starts: the figure fills the rest above it.
const CAPTION_AT: f32 = 0.7;

/// Points shown above where a link lands, so the line it lands on is not cut by the popover's top edge, and around
/// the page's text.
const ABOVE: f32 = 6.;
const AROUND: f32 = 8.;

/// The popover's width at most, in logical pixels.
const WIDTH: f32 = 420.;

/// The popover's distance from its link, and from the view's edges.
const GAP: f32 = 6.;
const MARGIN: f32 = 8.;

/// The band of a page of `size` points a preview shows, `[left, top, right, bottom]` in points from its top left. It
/// spans the page's text across (`glyphs`, once read; the whole page when its text is narrow or not read yet), starts
/// just above where the link lands (the text's top when it gives none), or well above a figure's caption, and moves
/// up to end at the text's bottom when it would run past it.
pub fn band(size: (f32, f32), lands: Option<f32>, glyphs: &[PageGlyph]) -> [f32; 4] {
    let (wide, high) = size;
    let mut text = [0., 0., wide, high];
    if let Some(first) = glyphs.first() {
        let ink = glyphs.iter().fold(first.rect, |[l, t, r, b], glyph| {
            [
                l.min(glyph.rect[0]),
                t.min(glyph.rect[1]),
                r.max(glyph.rect[2]),
                b.max(glyph.rect[3]),
            ]
        });
        text = [
            (ink[0] - AROUND).max(0.),
            (ink[1] - AROUND).max(0.),
            (ink[2] + AROUND).min(wide),
            (ink[3] + AROUND).min(high),
        ];
        // A page of a few words (a figure alone, a title) is shown across.
        if text[2] - text[0] < wide * 0.6 {
            (text[0], text[2]) = (0., wide);
        }
    }
    let caption = lands.is_some_and(|lands| opens_caption(glyphs, lands));
    let share = if caption { FIGURE_BAND } else { BAND };
    let tall = (high * share * (text[2] - text[0]) / wide).min(text[3] - text[1]);
    let top = match lands {
        Some(lands) if caption => lands - tall * CAPTION_AT,
        Some(lands) => lands - ABOVE,
        None => text[1],
    };
    let top = top.clamp(text[1], (text[3] - tall).max(text[1]));
    [text[0], top, text[2], top + tall]
}

/// Whether the line at `lands`, or just below it, starts with "Fig" (Figure, Fig.): a figure's caption.
fn opens_caption(glyphs: &[PageGlyph], lands: f32) -> bool {
    let below = |glyph: &&PageGlyph| glyph.rect[1] >= lands - 4.;
    let line = glyphs
        .iter()
        .filter(below)
        .map(|glyph| glyph.rect[1])
        .min_by(f32::total_cmp);
    let Some(line) = line.filter(|line| *line <= lands + 24.) else {
        return false;
    };
    // Its runs may start a little apart (a bold "Figure 5.1", then the caption): its leftmost glyph starts it.
    let on_line = |glyph: &PageGlyph| (glyph.rect[1] - line).abs() < 3.;
    let start = glyphs
        .iter()
        .enumerate()
        .filter(|(_, glyph)| on_line(glyph))
        .min_by(|(_, a), (_, b)| a.rect[0].total_cmp(&b.rect[0]))
        .map_or(0, |(at, _)| at);
    let words: String = glyphs[start..]
        .iter()
        .filter(|glyph| on_line(glyph))
        .take(8)
        .map(|glyph| glyph.text.as_str())
        .collect();
    words.trim_start().starts_with("Fig")
}

/// The popover's width in a view `view_width` pixels wide.
pub fn width(view_width: f32) -> f32 {
    WIDTH.min(view_width - 2. * MARGIN).max(0.)
}

/// The height a popover may take beside the link at `link` in `view` (`[left, top, right, bottom]`, window pixels):
/// the taller side of the link, so it covers none of the link's line; the whole view when neither side has room for
/// `LEAST`, or before the link is placed.
pub fn room(link: Option<[f32; 4]>, view: [f32; 4]) -> f32 {
    let whole = view[3] - view[1] - 2. * MARGIN;
    let Some(link) = link else {
        return whole;
    };
    let side = (view[3] - MARGIN - link[3] - GAP).max(link[1] - GAP - view[1] - MARGIN);
    if side >= LEAST { side } else { whole }
}

/// The least height a popover takes beside its link, rather than over it: a few legible lines.
const LEAST: f32 = 160.;

/// The pixels per point a popover shows `band` at in a view `view_width` wide, `chrome` being the popover's own width
/// and height around the band: as wide as `width` lets it be, and no taller than `room`.
pub fn scale(band: [f32; 4], view_width: f32, room: f32, chrome: (f32, f32)) -> f32 {
    let (wide, tall) = ((band[2] - band[0]).max(1.), (band[3] - band[1]).max(1.));
    ((width(view_width) - chrome.0) / wide)
        .min((room - chrome.1) / tall)
        .max(0.)
}

/// Where a popover of `size` goes for the link at `link`, both in window pixels, inside `view` (`[left, top, right,
/// bottom]`): below the link, or above it when it fits only there, starting at the link's left; kept inside the view.
pub fn place(link: [f32; 4], (wide, high): (f32, f32), view: [f32; 4]) -> (f32, f32) {
    let x = link[0].min(view[2] - MARGIN - wide).max(view[0] + MARGIN);
    let below = link[3] + GAP;
    let above = link[1] - GAP - high;
    let fits_below = below + high <= view[3] - MARGIN;
    let y = if fits_below || above < view[1] + MARGIN {
        below
    } else {
        above
    };
    (x, y.min(view[3] - MARGIN - high).max(view[1] + MARGIN))
}

/// `address` in at most `most` characters: cut in the middle, where an address says least.
pub fn middle_cut(address: &str, most: usize) -> String {
    let count = address.chars().count();
    if count <= most {
        return address.to_string();
    }
    let kept = most.saturating_sub(1);
    let head = kept.div_ceil(2);
    let tail = kept - head;
    let start: String = address.chars().take(head).collect();
    let end: String = address.chars().skip(count - tail).collect();
    format!("{start}…{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: (f32, f32) = (612., 792.);

    fn glyph(text: &str, rect: [f32; 4]) -> PageGlyph {
        PageGlyph {
            text: text.into(),
            rect,
            em: 10.,
        }
    }

    /// A page's text from 72 to 540 points across and 72 to 720 down, with a figure's caption 500 down: its bold
    /// "Figure" drawn after the rest of its line, and starting a little lower.
    fn page_text() -> Vec<PageGlyph> {
        vec![
            glyph("Body", [72., 72., 540., 84.]),
            glyph("A shallow network.", [130., 499.5, 400., 509.]),
            glyph("Figure 2.1", [72., 500.5, 125., 509.]),
            glyph("End", [72., 708., 540., 720.]),
        ]
    }

    #[test]
    fn the_band_starts_just_above_where_the_link_lands_and_a_fit_link_shows_the_pages_top() {
        let tall = 792. * BAND;
        assert_eq!(band(LETTER, Some(300.), &[]), [0., 294., 612., 294. + tall]);
        assert_eq!(
            band(LETTER, None, &[]),
            [0., 0., 612., tall],
            "a /Fit link lands at the top"
        );
        assert_eq!(
            band(LETTER, Some(2.), &[]),
            [0., 0., 612., tall],
            "never above the page"
        );
    }

    #[test]
    fn a_band_near_the_pages_bottom_moves_up_to_end_there() {
        let [_, top, _, bottom] = band(LETTER, Some(760.), &[]);
        assert_eq!(bottom, 792.);
        assert!((bottom - top - 792. * BAND).abs() < 1e-3, "still as tall: {top}");
    }

    #[test]
    fn once_the_page_is_read_the_band_spans_its_text_and_ends_at_its_bottom() {
        let text = page_text();
        let [left, top, right, bottom] = band(LETTER, None, &text);
        assert_eq!((left, top, right), (64., 64., 548.), "the text and 8 points around");
        // As wide a popover shows the narrower band larger, so it is less tall, in the same shape.
        assert!((bottom - top - 792. * BAND * 484. / 612.).abs() < 1e-3);
        let [_, _, _, bottom] = band(LETTER, Some(700.), &text);
        assert_eq!(bottom, 728., "moved up to end at the text's bottom");
        let narrow = [glyph("Notes", [72., 72., 120., 84.])];
        assert_eq!(
            band(LETTER, None, &narrow)[..3],
            [0., 64., 612.],
            "a few words: shown across"
        );
    }

    #[test]
    fn a_link_to_a_figures_caption_shows_the_figure_above_it() {
        let text = page_text();
        let [_, top, _, bottom] = band(LETTER, Some(497.), &text);
        let tall = 792. * FIGURE_BAND * 484. / 612.;
        assert!((bottom - top - tall).abs() < 1e-3, "taller than an equation's band");
        assert!(
            (top - (497. - tall * CAPTION_AT)).abs() < 1e-3,
            "the caption 70% down: {top}"
        );
        // Landing on a line that is no caption starts the band there.
        assert_eq!(band(LETTER, Some(80.), &text)[1], 74.);
    }

    #[test]
    fn the_popover_goes_under_its_link_or_over_it_and_stays_inside_the_view() {
        let view = [0., 0., 380., 600.];
        let size = (width(380.), 220.);
        assert_eq!(size.0, 364., "a narrow view takes the popover's width in");
        // Under a link near the top, from the link's left, moved left to stay in the view.
        assert_eq!(place([200., 100., 260., 112.], size, view), (8., 118.));
        // Over a link near the bottom.
        assert_eq!(place([20., 500., 80., 512.], size, view), (8., 274.));
        // A wide view leaves it at the link's left, at its full width.
        assert_eq!(width(720.), 420.);
        assert_eq!(
            place([40., 100., 90., 112.], (420., 220.), [0., 0., 720., 600.]),
            (40., 118.)
        );
        // Too tall for either side: under the link, kept inside.
        let (_, y) = place([20., 300., 80., 312.], (364., 400.), view);
        assert_eq!(y, 192.);
    }

    #[test]
    fn the_popover_is_as_wide_as_it_may_be_but_no_taller_than_the_side_of_its_link_with_more_room() {
        let band = [0., 100., 612., 600.];
        let view = [0., 100., 720., 600.];
        // 420 wide less 8 of padding, over 612 points, with the whole view's height.
        assert_eq!(scale(band, 720., room(None, view), (8., 28.)), 412. / 612.);
        // A link 300 down: 600 − 8 − 312 − 6 = 274 below it, more than the 186 above. Its 500 points fit in 274 − 28.
        let beside = room(Some([40., 300., 90., 312.]), view);
        assert_eq!(beside, 274.);
        assert_eq!(scale(band, 720., beside, (8., 28.)), 246. / 500.);
        // A short view with no side tall enough: the whole view, over the link.
        assert_eq!(room(Some([40., 200., 90., 212.]), [0., 100., 720., 330.]), 214.);
    }

    #[test]
    fn a_long_address_is_cut_in_the_middle() {
        assert_eq!(middle_cut("https://udlbook.github.io", 40), "https://udlbook.github.io");
        let cut = middle_cut(
            "https://github.com/udlbook/udlbook/blob/main/Notebooks/Chap05/5_1_Least_Squares.ipynb",
            30,
        );
        assert_eq!(cut.chars().count(), 30);
        assert!(
            cut.starts_with("https://github.") && cut.ends_with("Squares.ipynb"),
            "{cut}"
        );
        assert!(cut.contains('…'));
    }
}
