//! A PDF link preview shows a page band or a web or mail address beside the link.
//! A figure or table link can land above the drawing or rows. Show the band down to its numbered caption
//! ("Figure", "Fig.", "FIG.", "Table" or "TABLE"). The canvas draws the popover in `file_view/pdf_canvas.rs`.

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

/// The preview rectangle in points from the page's top left. A plain link shows a few lines at its landing.
/// A link above a figure or table shows it down through its caption. A link on the caption shows the drawing
/// above it or, for a table without a drawing above, the rows below it.
pub fn band(size: (f32, f32), lands: Option<f32>, glyphs: &[PageGlyph], ink: &[[f32; 4]]) -> [f32; 4] {
    let (wide, high) = size;
    let mut text = [0., 0., wide, high];
    let mut text_width = wide;
    let mut visible = glyphs.iter().filter(|g| valid(g));
    if let Some(first) = visible.next() {
        let ink = visible.fold(first.rect, |[l, t, r, b], glyph| {
            [
                l.min(glyph.rect[0]),
                t.min(glyph.rect[1]),
                r.max(glyph.rect[2]),
                b.max(glyph.rect[3]),
            ]
        });
        text_width = ink[2] - ink[0];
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
    let height = |share: f32| (high * share * (text[2] - text[0]) / wide).min(text[3] - text[1]);
    let bounds = |top: f32, bottom: f32| {
        let top = top.max(0.).min((high - 1.).max(0.));
        [text[0], top, text[2], bottom.max(top + 1.).min(high)]
    };
    let table_band = |caption: f32| {
        let top = (caption - ABOVE).max(text[1]);
        let end = caption_end(glyphs, caption) + AROUND;
        bounds(top, (top + height(FIGURE_BAND)).min(text[3]).max(end))
    };
    if let Some(lands) = lands {
        let rows = rows(glyphs);
        if let Some(caption) = caption_over(&rows, lands) {
            return table_band(caption.top);
        }
        if let Some(caption) = caption_at(&rows, lands, text_width) {
            let drawing = figure_top(ink, caption.top, size).map(|y| y - AROUND);
            let end = || caption_end(glyphs, caption.top) + AROUND;
            if !caption.landed {
                let top = (lands - ABOVE).max(text[1]);
                return bounds(top.min(drawing.unwrap_or(top)), end());
            }
            if let Some(top) = drawing {
                return bounds(top, end());
            }
            if caption.kind == CaptionKind::Table {
                return table_band(caption.top);
            }
            let tall = height(FIGURE_BAND);
            let top = (lands - tall * CAPTION_AT).clamp(text[1], (text[3] - tall).max(text[1]));
            return bounds(top, top + tall);
        }
    }
    let tall = height(BAND);
    let top = lands.map_or(text[1], |y| y - ABOVE);
    let top = top.clamp(text[1], (text[3] - tall).max(text[1]));
    bounds(top, top + tall)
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

// Group nearby glyph tops, but keep columns separated by a gutter in distinct rows.
const ROW_TOP: f32 = 3.;
const ROW_GAP_EM: f32 = 1.5;
const LANDS_ABOVE: f32 = 4.;
const LANDS_BELOW: f32 = 24.;

/// PROVISIONAL: maximum gap in points from a table caption to the link destination below it.
const OVER_GAP: f32 = 12.;

// Short labels and small table cells can sit between a link target and its caption.
const PROSE_GLYPHS: usize = 30;
const PROSE_WIDTH: f32 = 0.35;
const PROSE_EM: f32 = 0.9;
const PROSE_ROWS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptionKind {
    Figure,
    Table,
}

struct Caption {
    top: f32,
    kind: CaptionKind,
    landed: bool,
}

struct Row {
    rect: [f32; 4],
    em: f32,
    glyphs: usize,
    text: String,
}

fn valid(glyph: &PageGlyph) -> bool {
    let [l, t, r, b] = glyph.rect;
    l < r && t < b && glyph.rect.iter().all(|v| v.is_finite())
}

fn rows(glyphs: &[PageGlyph]) -> Vec<Row> {
    let mut sorted: Vec<_> = glyphs
        .iter()
        .filter(|g| valid(g) && !g.text.trim().is_empty())
        .collect();
    sorted.sort_unstable_by(|a, b| {
        a.rect[1]
            .total_cmp(&b.rect[1])
            .then_with(|| a.rect[0].total_cmp(&b.rect[0]))
    });
    let mut rows = Vec::new();
    let mut rest = sorted.as_mut_slice();
    while let Some(first) = rest.first() {
        let count = rest.partition_point(|g| g.rect[1] - first.rect[1] < ROW_TOP);
        let (line, next) = rest.split_at_mut(count);
        rest = next;
        line.sort_unstable_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        for group in line.chunk_by(|a, b| b.rect[0] - a.rect[2] <= ROW_GAP_EM * a.em.max(b.em).max(1.)) {
            let first = group[0];
            let mut row = Row {
                rect: first.rect,
                em: first.em,
                glyphs: group.len(),
                text: first.text.to_string(),
            };
            let mut prev = first;
            for &g in &group[1..] {
                if crate::reader::parted(prev, g) {
                    row.text.push(' ');
                }
                row.text.push_str(&g.text);
                row.rect[1] = row.rect[1].min(g.rect[1]);
                row.rect[2] = row.rect[2].max(g.rect[2]);
                row.rect[3] = row.rect[3].max(g.rect[3]);
                row.em = row.em.max(g.em);
                prev = g;
            }
            rows.push(row);
        }
    }
    rows.sort_unstable_by(|a, b| {
        a.rect[1]
            .total_cmp(&b.rect[1])
            .then_with(|| a.rect[0].total_cmp(&b.rect[0]))
    });
    rows
}

fn caption_kind(text: &str) -> Option<CaptionKind> {
    let text = text.trim_start();
    let label = text.split(|c: char| !c.is_ascii_alphabetic()).next()?;
    let kind = if label.eq_ignore_ascii_case("figure") || label.eq_ignore_ascii_case("fig") {
        CaptionKind::Figure
    } else if label.eq_ignore_ascii_case("table") {
        CaptionKind::Table
    } else {
        return None;
    };
    let number = text[label.len()..]
        .trim_start_matches('.')
        .split_whitespace()
        .next()?
        .trim_end_matches(['.', ':', ')']);
    let roman =
        (1..=6).contains(&number.len()) && number.bytes().all(|c| matches!(c, b'I' | b'V' | b'X' | b'L' | b'C'));
    (number.starts_with(|c: char| c.is_ascii_digit()) || roman).then_some(kind)
}

fn prose(row: &Row, caption_em: f32, text_width: f32) -> bool {
    row.glyphs >= PROSE_GLYPHS
        && row.rect[2] - row.rect[0] >= PROSE_WIDTH * text_width
        && row.em >= PROSE_EM * caption_em
}

/// Some table links land immediately after the last line of the caption, before the rows.
fn caption_over(rows: &[Row], lands: f32) -> Option<Caption> {
    let mut above = rows.iter().rev();
    let mut current = above.find(|row| row.rect[3] <= lands + LANDS_ABOVE && lands - row.rect[3] <= OVER_GAP)?;
    for _ in 0..CAPTION_LINES {
        if let Some(kind) = caption_kind(&current.text) {
            return (kind == CaptionKind::Table).then_some(Caption {
                top: current.rect[1],
                kind,
                landed: true,
            });
        }
        let [left, top, right, _] = current.rect;
        current = above.find(|row| {
            row.rect[3] <= top + 1.
                && top - row.rect[3] <= 0.8 * current.em
                && (row.em - current.em).abs() <= 0.05 * current.em
                && row.rect[0] < right
                && row.rect[2] > left
        })?;
    }
    None
}

fn caption_at(rows: &[Row], lands: f32, text_width: f32) -> Option<Caption> {
    let start = lands - LANDS_ABOVE;
    let rows = &rows[rows.partition_point(|r| r.rect[1] < start)..];
    let first = rows.first()?.rect[1];
    for (index, row) in rows.iter().enumerate() {
        let Some(kind) = caption_kind(&row.text) else { continue };
        let [left, top, right, _] = row.rect;
        let landed = first <= lands + LANDS_BELOW && top - first < ROW_TOP;
        // Paragraphs in the other column do not separate a drawing from its caption.
        if !landed {
            let mut between = rows[..index].iter().filter(|r| {
                let [l, t, rgt, _] = r.rect;
                t > start
                    && t < top
                    && prose(r, row.em, text_width)
                    && right.min(rgt) - left.max(l) >= (right - left).min(rgt - l) * 0.5
            });
            if between.nth(PROSE_ROWS - 1).is_some() {
                continue;
            }
        }
        return Some(Caption { top, kind, landed });
    }
    None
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

    mod caption_band {
        use super::*;

        fn fixture(stream: &str) -> (Vec<PageGlyph>, Vec<[f32; 4]>) {
            use crate::pdf::tests::{pdf_pages, read_pages};
            let (glyphs, ink, _) = read_pages(pdf_pages(&[stream])).remove(0);
            (glyphs, ink)
        }

        fn tops(glyphs: &[PageGlyph], em: f32) -> (f32, f32) {
            let mut matching = glyphs.iter().filter(|g| (g.em - em).abs() < 0.1);
            let first = matching.next().unwrap();
            matching.fold((first.rect[1], first.rect[3]), |(top, bottom), g| {
                (top.min(g.rect[1]), bottom.max(g.rect[3]))
            })
        }

        fn table_rows(y: usize, count: usize) -> String {
            let row = "(convolution 7x7/2 112x112x64 1 2.7K 34M and more cells) Tj 0 -10 Td ";
            format!("BT /F1 6 Tf 72 {y} Td {} ET", row.repeat(count))
        }

        mod landing_after_caption {
            use super::*;

            #[test]
            fn a_table_caption_set_above_its_rows_with_the_link_under_it_is_in_the_band() {
                let (text, ink) = fixture(&format!(
                    "BT /F1 7 Tf 72 760 Td (Table 4.3: A wide table with invented data about three people living in the UK.) Tj
                     0 -9.6 Td (caption also extends into the margin.) Tj ET
                     {}
                     BT /F1 10 Tf 72 600 Td (It is the user's responsibility to adjust the width of the table.) Tj ET
                     BT /F1 10 Tf 72 100 Td (Text near the page bottom.) Tj ET",
                    table_rows(735, 4)
                ));
                let (caption_top, caption_bottom) = tops(&text, 7.);
                let lands = caption_bottom + 6.;
                let [_, top, _, bottom] = band(LETTER, Some(lands), &text, &ink);
                assert!((caption_top - ABOVE - 0.01..=caption_top).contains(&top));
                assert!(bottom >= tops(&text, 6.).1);
            }

            #[test]
            fn a_section_link_under_a_figure_caption_keeps_the_plain_band() {
                let (text, ink) = fixture(
                    "BT /F1 9 Tf 72 700 Td (Figure 2: A plot of the runs.) Tj ET
                     BT /F1 12 Tf 72 682 Td (3 Results) Tj ET
                     BT /F1 10 Tf 72 660 Td (Body text of the results section goes on for a while here.) Tj
                     0 -12 Td (More body text follows on the next line of it.) Tj ET
                     BT /F1 10 Tf 72 100 Td (Text near the page bottom.) Tj ET",
                );
                let lands = tops(&text, 9.).1 + 4.;
                let [_, top, _, _] = band(LETTER, Some(lands), &text, &ink);
                assert!((top - (lands - ABOVE)).abs() < 0.01);
            }
        }

        #[test]
        fn a_table_anchored_above_its_rows_shows_down_to_its_caption_below() {
            let (text, ink) = fixture(&format!(
                "BT /F1 10 Tf 72 740 Td (This paragraph of body text runs above the table and says enough.) Tj ET
             {}
             BT /F1 9 Tf 150 620 Td (Table 1: A small table of layers.) Tj ET
             BT /F1 10 Tf 72 580 Td (Body text continues below the table with more words in it.) Tj ET",
                table_rows(700, 6)
            ));
            let start = tops(&text, 6.).0;
            let end = tops(&text, 9.).1;
            let [_, top, _, bottom] = band(LETTER, Some(start - 2.), &text, &ink);
            assert!(top <= start);
            assert!((end..=end + AROUND + 0.01).contains(&bottom), "{bottom} vs {end}");
        }

        #[test]
        fn a_table_whose_caption_is_on_top_shows_the_rows_under_it() {
            let (text, ink) = fixture(&format!(
                "BT /F1 9 Tf 72 700 Td (Table 2: Results of the runs.) Tj ET
             {}
             BT /F1 10 Tf 72 560 Td (Body text follows.) Tj 0 -12 Td (Another line.) Tj ET",
                table_rows(680, 9)
            ));
            let caption = tops(&text, 9.).0;
            let [_, top, _, bottom] = band(LETTER, Some(caption - 2.), &text, &ink);
            assert!((caption - ABOVE - 0.01..=caption).contains(&top));
            assert!(bottom >= tops(&text, 6.).1);
        }

        #[test]
        fn an_aps_figure_anchored_above_its_drawing_shows_down_to_the_upper_case_caption() {
            let (text, ink) = fixture(
                "BT /F1 9 Tf 72 760 Td (PRL 116, 061102 (2016)) Tj ET
             0.8 g 72 300 468 380 re f 0 g
             BT /F1 9 Tf 72 270 Td (FIG. 2. The signal seen by both detectors over time.) Tj
             0 -11 Td (A second caption line of the figure.) Tj ET
             BT /F1 10 Tf 72 200 Td (Body text under the caption goes on here.) Tj ET",
            );
            let [_, top, _, bottom] = band(LETTER, Some(108.), &text, &ink);
            assert!(top <= 112.);
            assert!(bottom >= tops(&text, 9.).1 && bottom < tops(&text, 10.).0);
        }

        #[test]
        fn a_one_column_figure_in_a_two_column_page_finds_its_caption_past_the_other_columns_prose() {
            let (text, ink) = fixture(&format!(
                "0.8 g 72 450 218 230 re f 0 g
             BT /F1 9 Tf 72 420 Td (Figure 3: A one-column figure.) Tj ET
             BT /F1 10 Tf 320 690 Td {} ET",
                "(the right column carries ordinary prose here) Tj 0 -12 Td ".repeat(25)
            ));
            let [_, top, _, bottom] = band(LETTER, Some(108.), &text, &ink);
            assert!(top <= 112.);
            assert!(bottom >= tops(&text, 9.).1);
        }

        #[test]
        fn a_link_to_a_heading_above_paragraphs_does_not_reach_down_to_a_later_caption() {
            let (text, ink) = fixture(&format!(
                "BT /F1 12 Tf 72 700 Td (2. Method) Tj ET
             BT /F1 10 Tf 72 680 Td {} ET
             BT /F1 10 Tf 72 400 Td (More prose.) Tj 0 -100 Td (More prose.) Tj ET
             0.8 g 72 150 300 200 re f 0 g
             BT /F1 9 Tf 72 120 Td (Figure 4: A later figure.) Tj ET
             BT /F1 10 Tf 72 80 Td (The last line of body text on the page.) Tj ET",
                "(The method trains the network on many images at once.) Tj 0 -12 Td ".repeat(4)
            ));
            let lands = tops(&text, 12.).0 - 2.;
            let [_, top, _, bottom] = band(LETTER, Some(lands), &text, &ink);
            assert!(bottom < tops(&text, 9.).0);
            assert!((top - (lands - ABOVE)).abs() < 0.01);
        }

        #[test]
        fn caption_kind_reads_figure_and_table_labels_in_any_case_with_digits_or_roman_numbers() {
            for label in [
                "Figure 3: GoogLeNet network",
                "Fig. 3",
                "Fig.3 shows",
                "FIG. 1. The gravitational",
                "Figure 5.1 A shallow network",
            ] {
                assert_eq!(caption_kind(label), Some(CaptionKind::Figure), "{label}");
            }
            for label in ["Table 1: GoogLeNet", "TABLE I. Source parameters", "Table IV"] {
                assert_eq!(caption_kind(label), Some(CaptionKind::Table), "{label}");
            }
            for label in [
                "Figures 3 and 4 show",
                "Table of contents",
                "Figure: none",
                "Fig",
                "Tabletop 3",
                "",
            ] {
                assert_eq!(caption_kind(label), None, "{label}");
            }
        }

        #[test]
        fn rows_split_two_columns_at_one_height() {
            let lines = rows(&[
                glyph("right", [320., 50., 350., 60.]),
                glyph("side", [104., 52., 124., 62.]),
                glyph("left", [72., 50., 100., 60.]),
            ]);
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0].text, "left side");
            assert_eq!(lines[1].text, "right");
        }

        #[test]
        fn band_is_fast_on_a_dense_page() {
            let mut text = Vec::new();
            for line in 0..200 {
                for col in 0..100 {
                    let x = 6. * col as f32;
                    let y = 7. * line as f32;
                    text.push(PageGlyph {
                        text: "x".into(),
                        rect: [x, y, x + 6., y + 6.],
                        em: 6.,
                    });
                }
            }
            text.push(glyph("Figure 1", [72., 1400., 120., 1410.]));
            let start = std::time::Instant::now();
            let shown = band((612., 1500.), Some(0.), &text, &[]);
            let elapsed = start.elapsed();
            assert!(shown[3] >= 1410.);
            // Loose enough for a debug build on a busy machine; a pass over every pair of glyphs takes seconds.
            assert!(elapsed < std::time::Duration::from_millis(500), "{elapsed:?}");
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
