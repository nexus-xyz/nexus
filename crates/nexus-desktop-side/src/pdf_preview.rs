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

/// How far down a figure's band its caption starts, when no drawing was found above it: the figure fills the rest.
const CAPTION_AT: f32 = 0.7;

/// The most white space, in points, between two parts of one figure (a row of plots and the next).
const FIGURE_GAP: f32 = 24.;

/// The most white space, in points, between a figure's drawing and its caption.
const CAPTION_GAP: f32 = 40.;

/// The most lines of a caption a band shows: a long one (a figure with its panels explained) runs past six.
const CAPTION_LINES: usize = 12;

/// The popover's padding around the page band, and the height of the page label under it.
pub const PAD: f32 = 4.;
pub const FOOTER: f32 = 24.;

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
/// just above where the link lands (the text's top when it gives none), and moves up to end at the text's bottom when
/// it would run past it. For a figure's caption it starts at the top of the figure drawn above it (`ink`, the boxes of
/// the page's paths and images) and ends under the caption; with no drawing found it starts well above the caption.
pub fn band(size: (f32, f32), lands: Option<f32>, glyphs: &[PageGlyph], ink: &[[f32; 4]]) -> [f32; 4] {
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
    let caption = lands.and_then(|lands| caption_line(glyphs, lands));
    // A figure drawn above its caption: the band is the drawing from its top, and the caption under it.
    if let Some(caption) = caption
        && let Some(figure) = figure_top(ink, caption, size)
    {
        let top = (figure - AROUND).max(0.);
        let bottom = (caption_end(glyphs, caption) + AROUND).min(high);
        return [text[0], top, text[2], bottom.max(top + 1.)];
    }
    let share = if caption.is_some() { FIGURE_BAND } else { BAND };
    let tall = (high * share * (text[2] - text[0]) / wide).min(text[3] - text[1]);
    let top = match lands {
        Some(lands) if caption.is_some() => lands - tall * CAPTION_AT,
        Some(lands) => lands - ABOVE,
        None => text[1],
    };
    let top = top.clamp(text[1], (text[3] - tall).max(text[1]));
    [text[0], top, text[2], top + tall]
}

/// The top of the drawing above a caption that starts at `caption` down the page: the highest path or image in the
/// run of them that reaches up from the caption (the first within `CAPTION_GAP` of it), each within `FIGURE_GAP` of the next. Marks that cover the page
/// (a background) and any not above the caption are no part of it. None when nothing is drawn right above it.
fn figure_top(ink: &[[f32; 4]], caption: f32, (wide, high): (f32, f32)) -> Option<f32> {
    let mut marks: Vec<&[f32; 4]> = ink
        .iter()
        .filter(|mark| mark[3] <= caption + 2. && mark[3] > mark[1] && mark[2] > mark[0])
        .filter(|mark| !(mark[2] - mark[0] > wide * 0.9 && mark[3] - mark[1] > high * 0.9))
        .collect();
    marks.sort_by(|a, b| b[3].total_cmp(&a[3]));
    let mut top = caption;
    let mut found = false;
    for mark in marks {
        // The white space between a figure and its caption is wider than the one inside it.
        if top - mark[3] > if found { FIGURE_GAP } else { CAPTION_GAP } {
            break;
        }
        found = true;
        top = top.min(mark[1]);
    }
    found.then_some(top)
}

/// How far down the page a caption starting at `caption` ends: its lines, in the caption's font size, up to
/// `CAPTION_LINES` of them, each starting soon after the last ends.
fn caption_end(glyphs: &[PageGlyph], caption: f32) -> f32 {
    let em = glyphs
        .iter()
        .find(|glyph| (glyph.rect[1] - caption).abs() < 3.)
        .map_or(10., |glyph| glyph.em);
    let mut rows: Vec<(f32, f32)> = glyphs
        .iter()
        .filter(|glyph| glyph.rect[1] >= caption - 3. && (glyph.em - em).abs() <= em * 0.05)
        .map(|glyph| (glyph.rect[1], glyph.rect[3]))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut line, mut end, mut lines) = (caption, caption, 0);
    for (top, bottom) in rows {
        // A glyph that starts well above the next line's baseline (a superscript, a tall symbol) is still on the line
        // it overlaps: only one that starts below the line's first half opens another.
        if top < line + em * 0.6 {
            end = end.max(bottom);
            continue;
        }
        if top - end > em * 0.8 || lines + 1 >= CAPTION_LINES {
            break;
        }
        (line, end, lines) = (top, bottom, lines + 1);
    }
    end
}

/// The top of the line at `lands`, or just below it, when it starts with "Fig" (Figure, Fig.): a figure's caption.
fn caption_line(glyphs: &[PageGlyph], lands: f32) -> Option<f32> {
    let below = |glyph: &&PageGlyph| glyph.rect[1] >= lands - 4.;
    let line = glyphs
        .iter()
        .filter(below)
        .map(|glyph| glyph.rect[1])
        .min_by(f32::total_cmp);
    let line = line.filter(|line| *line <= lands + 24.)?;
    opens_caption(glyphs, line).then_some(line)
}

/// Whether the line at `line` starts with "Fig".
fn opens_caption(glyphs: &[PageGlyph], line: f32) -> bool {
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

/// What a popover of a page band looks like at `scale` pixels per point, in pixels: the band's width and height, the
/// popover's width and height, and where its page label starts (from the popover's top, right under the band).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub inner: f32,
    pub band_high: f32,
    pub wide: f32,
    pub high: f32,
    pub footer_top: f32,
}

/// The popover around `band` drawn at `scale`: the band whole, the label under it.
pub fn frame(band: [f32; 4], scale: f32) -> Frame {
    let (inner, band_high) = ((band[2] - band[0]) * scale, (band[3] - band[1]) * scale);
    let footer_top = PAD + band_high;
    Frame {
        inner,
        band_high,
        wide: inner + 2. * PAD,
        high: footer_top + FOOTER,
        footer_top,
    }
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
        assert_eq!(band(LETTER, Some(300.), &[], &[]), [0., 294., 612., 294. + tall]);
        assert_eq!(
            band(LETTER, None, &[], &[]),
            [0., 0., 612., tall],
            "a /Fit link lands at the top"
        );
        assert_eq!(
            band(LETTER, Some(2.), &[], &[]),
            [0., 0., 612., tall],
            "never above the page"
        );
    }

    #[test]
    fn a_band_near_the_pages_bottom_moves_up_to_end_there() {
        let [_, top, _, bottom] = band(LETTER, Some(760.), &[], &[]);
        assert_eq!(bottom, 792.);
        assert!((bottom - top - 792. * BAND).abs() < 1e-3, "still as tall: {top}");
    }

    #[test]
    fn once_the_page_is_read_the_band_spans_its_text_and_ends_at_its_bottom() {
        let text = page_text();
        let [left, top, right, bottom] = band(LETTER, None, &text, &[]);
        assert_eq!((left, top, right), (64., 64., 548.), "the text and 8 points around");
        // As wide a popover shows the narrower band larger, so it is less tall, in the same shape.
        assert!((bottom - top - 792. * BAND * 484. / 612.).abs() < 1e-3);
        let [_, _, _, bottom] = band(LETTER, Some(700.), &text, &[]);
        assert_eq!(bottom, 728., "moved up to end at the text's bottom");
        let narrow = [glyph("Notes", [72., 72., 120., 84.])];
        assert_eq!(
            band(LETTER, None, &narrow, &[])[..3],
            [0., 64., 612.],
            "a few words: shown across"
        );
    }

    #[test]
    fn a_link_to_a_figures_caption_shows_the_figure_above_it() {
        let text = page_text();
        let [_, top, _, bottom] = band(LETTER, Some(497.), &text, &[]);
        let tall = 792. * FIGURE_BAND * 484. / 612.;
        assert!((bottom - top - tall).abs() < 1e-3, "taller than an equation's band");
        assert!(
            (top - (497. - tall * CAPTION_AT)).abs() < 1e-3,
            "the caption 70% down: {top}"
        );
        // Landing on a line that is no caption starts the band there.
        assert_eq!(band(LETTER, Some(80.), &text, &[])[1], 74.);
    }

    #[test]
    fn a_figures_band_starts_at_the_top_of_its_drawing_however_tall_it_is() {
        let text = page_text();
        // Three rows of plots from 100 down to 480, then a caption at 500: more than 70% of the old band above it.
        let ink = [
            [100., 100., 500., 200.],
            [100., 210., 500., 310.],
            [100., 320., 500., 420.],
            [100., 440., 500., 480.],
            [0., 0., 612., 792.],
        ];
        let [_, top, _, bottom] = band(LETTER, Some(497.), &text, &ink);
        assert_eq!(top, 92., "8 points above the first row");
        assert!(
            bottom > 509. && bottom < 560.,
            "the caption's line and a little more: {bottom}"
        );
        assert!(
            band(LETTER, Some(497.), &text, &[])[1] > 100.,
            "the fixed share cuts the first row"
        );
    }

    #[test]
    fn a_figure_stops_at_a_gap_and_a_caption_with_no_drawing_above_keeps_the_fixed_share() {
        let text = page_text();
        // A rule far above (a header's) is no part of the figure.
        let ink = [[72., 60., 540., 61.], [100., 300., 500., 480.]];
        assert_eq!(band(LETTER, Some(497.), &text, &ink)[1], 292.);
        // Drawings below the caption are none of it: the band is the one with no drawing.
        let below = [[100., 520., 500., 600.]];
        assert_eq!(
            band(LETTER, Some(497.), &text, &below),
            band(LETTER, Some(497.), &text, &[])
        );
    }

    /// A tall figure (100 to 420 down) with a caption of nine lines from 440, 11 points apart in a 10 point font, one of
    /// them with a superscript that starts above its line, and body text well below it.
    fn long_caption_page() -> (Vec<PageGlyph>, Vec<[f32; 4]>, f32) {
        let mut text = vec![glyph("Body", [72., 72., 540., 84.])];
        for line in 0..9 {
            let top = 440. + line as f32 * 11.;
            let words = if line == 0 {
                "Figure 1.1 A long caption"
            } else {
                "A long caption line"
            };
            text.push(glyph(words, [72., top, 540., top + 10.]));
            if line == 4 {
                text.push(glyph("2", [200., top - 2.5, 206., top + 4.]));
            }
        }
        text.push(glyph("Body again", [72., 600., 540., 612.]));
        let ink = vec![[100., 100., 500., 420.]];
        (text, ink, 440.)
    }

    #[test]
    fn a_figures_band_includes_every_line_of_a_long_caption() {
        let (text, ink, caption) = long_caption_page();
        let [_, _, _, bottom] = band(LETTER, Some(caption - 2.), &text, &ink);
        let last = 440. + 8. * 11. + 10.;
        assert!(bottom >= last, "the ninth line ends at {last}: {bottom}");
        assert!(bottom < 600., "and the body below it is no part: {bottom}");
    }

    #[test]
    fn a_popover_never_cuts_its_band_and_scales_it_down_to_the_room() {
        let (text, ink, caption) = long_caption_page();
        let band = band(LETTER, Some(caption - 2.), &text, &ink);
        let view = [0., 0., 720., 900.];
        for room in [900., 400., 250.] {
            let shown = scale(band, 720., room, (2. * PAD, PAD + FOOTER));
            let frame = frame(band, shown);
            assert!(frame.high <= room + 1e-3, "inside the room {room}: {}", frame.high);
            assert!(frame.wide <= width(view[2]) + 1e-3);
            // The whole band is drawn: its pixels are its points at the scale, none left out.
            assert!((frame.band_high - (band[3] - band[1]) * shown).abs() < 1e-3);
            assert!((frame.inner - (band[2] - band[0]) * shown).abs() < 1e-3);
        }
    }

    #[test]
    fn the_pages_label_sits_under_the_band_and_covers_none_of_it() {
        let (text, ink, caption) = long_caption_page();
        let band = band(LETTER, Some(caption - 2.), &text, &ink);
        let frame = frame(band, 0.5);
        assert!(frame.footer_top >= PAD + frame.band_high, "under the band");
        assert_eq!(frame.high, frame.footer_top + FOOTER, "and inside the popover");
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
