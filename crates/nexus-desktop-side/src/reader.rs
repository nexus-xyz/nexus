//! The PDF reader's selection: which glyph a point falls on, the text between two glyphs, and the boxes to tint, on a
//! page and across pages (leaving out the running headers and footers between pages); which link a point falls on;
//! and which pages show together. Glyphs come from `pdf.rs` in
//! the order the page draws them, with boxes in any one unit (the page's logical pixels, or its points).

use super::pdf::{PageGlyph, PageLink};

/// One end of a selection: a page (from 0) and a glyph on it. Ends order as the pages read, a book's left page before
/// its right one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark {
    pub page: usize,
    pub glyph: usize,
}

fn height(glyph: &PageGlyph) -> f32 {
    (glyph.rect[3] - glyph.rect[1]).max(1.)
}

/// The glyph under `(x, y)`, else the nearest one on the same line, else the nearest one on the page. None on a page
/// without text.
pub fn glyph_at(glyphs: &[PageGlyph], x: f32, y: f32) -> Option<usize> {
    let inside = |g: &PageGlyph| x >= g.rect[0] && x <= g.rect[2] && y >= g.rect[1] && y <= g.rect[3];
    if let Some(hit) = glyphs.iter().position(inside) {
        return Some(hit);
    }
    let distance = |g: &PageGlyph| {
        let dx = (g.rect[0] - x).max(x - g.rect[2]).max(0.);
        let dy = (g.rect[1] - y).max(y - g.rect[3]).max(0.);
        // A glyph on the pointer's line beats a closer one above or below.
        dx + dy * 4.
    };
    glyphs
        .iter()
        .enumerate()
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .map(|(n, _)| n)
}

/// The pages shown together with page `page`, as `(first, count)`: one page, or with `spread` a printed book's
/// two-page spread, where page 1 stands alone on the right and then each even page faces the odd page after it.
pub fn shown_with(page: usize, spread: bool) -> (usize, usize) {
    match (spread, page.max(1)) {
        (false, page) => (page, 1),
        (true, 1) => (1, 1),
        (true, page) => (page - page % 2, 2),
    }
}

/// The page `step` turns from page `page` reach, within `pages`: a page each, or a spread each.
pub fn turned(page: usize, step: isize, spread: bool, pages: usize) -> usize {
    let (first, count) = shown_with(page, spread);
    let to = match step.signum() {
        1 => first + count,
        -1 if spread => shown_with(first.saturating_sub(1).max(1), true).0,
        -1 => first.saturating_sub(1),
        _ => first,
    };
    to.clamp(1, pages.max(1))
}

/// The link under `(x, y)`, if any.
pub fn link_at(links: &[PageLink], x: f32, y: f32) -> Option<&PageLink> {
    links
        .iter()
        .find(|link| x >= link.rect[0] && x <= link.rect[2] && y >= link.rect[1] && y <= link.rect[3])
}

/// Whether `next` starts a new line after `glyph`: it begins below the middle of `glyph`.
pub(crate) fn new_line(glyph: &PageGlyph, next: &PageGlyph) -> bool {
    next.rect[1] > glyph.rect[1] + height(glyph) * 0.5 || next.rect[3] < glyph.rect[1]
}

/// Whether a space parts `glyph` from `next`: a new line, or a word gap. Words part where the gap from one glyph's ink
/// to the next glyph is over 0.15 em: a word space is about a third of an em (TeX's shrinks to 0.22), the bearings
/// between two letters of a word under a tenth.
pub(crate) fn parted(glyph: &PageGlyph, next: &PageGlyph) -> bool {
    new_line(glyph, next) || next.rect[0] - glyph.rect[2] > glyph.em.max(1.) * 0.15
}

/// The text from glyph `a` to glyph `b` (either order), with a space where words or lines part (`parted`), whitespace
/// collapsed.
pub fn text_between(glyphs: &[PageGlyph], a: usize, b: usize) -> String {
    let (start, end) = (a.min(b), a.max(b).min(glyphs.len().saturating_sub(1)));
    let mut out = String::new();
    for n in start..=end {
        let Some(glyph) = glyphs.get(n) else { break };
        if n > start && parted(&glyphs[n - 1], glyph) {
            out.push(' ');
        }
        out.push_str(&glyph.text);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The boxes to tint for the selection from `a` to `b`: one per line, spanning its selected glyphs.
pub fn line_boxes(glyphs: &[PageGlyph], a: usize, b: usize) -> Vec<[f32; 4]> {
    let (start, end) = (a.min(b), a.max(b).min(glyphs.len().saturating_sub(1)));
    let mut boxes: Vec<[f32; 4]> = Vec::new();
    let mut last: Option<&PageGlyph> = None;
    for glyph in glyphs.iter().take(end + 1).skip(start) {
        // A mark drawn as a glyph of its own (a comma below, a combining accent) sits inside the line it marks, though
        // its box alone reads as a line of its own: it joins the line, rather than tinting over it a second time.
        let within = |line: &[f32; 4]| {
            let middle = (glyph.rect[1] + glyph.rect[3]) / 2.;
            middle > line[1] && middle < line[3] && glyph.rect[0] < line[2]
        };
        match (boxes.last_mut(), last) {
            (Some(line), Some(before)) if !new_line(before, glyph) || within(line) => {
                line[0] = line[0].min(glyph.rect[0]);
                line[1] = line[1].min(glyph.rect[1]);
                line[2] = line[2].max(glyph.rect[2]);
                line[3] = line[3].max(glyph.rect[3]);
            }
            _ => boxes.push(glyph.rect),
        }
        last = Some(glyph);
    }
    boxes
}

/// The glyphs of page `page`, which has `count`, that the selection from `a` to `b` (either order) covers, first and
/// last: from the first end to the page's end, all of a page between, from the page's start to the last end. None on
/// a page outside the selection or without text.
pub fn span_on(a: Mark, b: Mark, page: usize, count: usize) -> Option<(usize, usize)> {
    let (from, to) = (a.min(b), a.max(b));
    if count == 0 || page < from.page || page > to.page {
        return None;
    }
    let first = if page == from.page { from.glyph } else { 0 };
    let last = if page == to.page { to.glyph } else { count - 1 };
    Some((first.min(count - 1), last.min(count - 1)))
}

/// A page's glyphs and its height, in the glyphs' unit. A page whose text has not come, or one past the document's
/// last, has no glyphs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Page<'a> {
    /// Blocks in reading order. Without them, use draw order.
    pub blocks: Option<&'a crate::pdf_blocks::Blocks>,
    pub glyphs: &'a [PageGlyph],
    pub height: f32,
    /// The boxes of what else the page draws (`PageText::ink`); empty when not known.
    pub ink: &'a [[f32; 4]],
}

/// A figure's drawing is an ink box this many times a line's height, or taller; rules and underlines are not.
const FIGURE: f32 = 3.;

/// How far a caption's next line may differ in size from its first, as a share of it, and still be the caption's.
const CAPTION_SIZE: f32 = 0.08;

/// Whether `text` opens a caption: a label and a number ("Figure 3.1", "Fig. 3", "Table 2").
pub(crate) fn captions(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let label = words.next().unwrap_or_default().trim_end_matches('.');
    matches!(label, "Figure" | "Fig" | "Table" | "Algorithm")
        && words
            .next()
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether a line that does not start in lower case reads as a running header or footer: it starts or ends with a
/// number ("38 3 Shallow neural networks", "3.1 Universal approximation 39").
fn numbered(text: &str) -> bool {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    digit(text.chars().next()) || digit(text.chars().next_back())
}

/// What a page's first body text says of a word the page before broke with a hyphen (`resumes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resume {
    /// The word goes on here: the first and last glyph of its end, the first word of the first body line.
    Word(usize, usize),
    /// The body opens with a capital or a symbol: a new sentence, so the hyphen stays.
    New,
    /// The page has no body text, only what is passed over (a figure and its caption, say), so the word goes on at the
    /// next page that has some.
    #[default]
    Nothing,
}

/// Where the text of `page` that goes on from the page before begins: the first body line in reading order, when it
/// starts in lower case, its first word. The lines before it that belong to something else are passed over: a running
/// header or footer (`running`, each its first and last glyph, and any line that starts or ends with a number), the
/// lines a figure's drawing holds (`Page::ink`, when known), and a caption ("Figure 3.1 …") with the lines after it
/// of the same size.
pub fn resumes(page: Page<'_>, running: &[(usize, usize)]) -> Resume {
    let glyphs = page.glyphs;
    let mut caption: Option<f32> = None;
    for (first, last) in lines(glyphs) {
        if running.iter().any(|&(from, to)| first >= from && last <= to) {
            continue;
        }
        let ink = line_boxes(glyphs, first, last);
        let (left, right) = (
            ink.iter().map(|line| line[0]).fold(f32::MAX, f32::min),
            ink.iter().map(|line| line[2]).fold(f32::MIN, f32::max),
        );
        let (top, bottom) = (
            ink.iter().map(|line| line[1]).fold(f32::MAX, f32::min),
            ink.iter().map(|line| line[3]).fold(f32::MIN, f32::max),
        );
        let tall = (bottom - top).max(1.);
        let drawn = page
            .ink
            .iter()
            .any(|b| b[3] - b[1] >= tall * FIGURE && b[0] <= left && b[2] >= right && b[1] <= top && b[3] >= bottom);
        if drawn {
            continue;
        }
        let text = text_between(glyphs, first, last);
        let em = glyphs[first].em;
        if captions(&text) {
            caption = Some(em);
            continue;
        }
        if let Some(size) = caption {
            if (em - size).abs() <= size * CAPTION_SIZE {
                continue;
            }
            caption = None;
        }
        if !text.starts_with(char::is_lowercase) {
            if numbered(&text) {
                continue;
            }
            return Resume::New;
        }
        let mut end = first;
        while end < last
            && !parted(&glyphs[end], &glyphs[end + 1])
            && !glyphs[end + 1].text.starts_with(char::is_whitespace)
        {
            end += 1;
        }
        return Resume::Word(first, end);
    }
    Resume::Nothing
}

/// Whether `text` ends on a word broken by a hyphen after a letter, as a line's end or a page's.
pub fn broken(text: &str) -> bool {
    let mut back = text.chars().rev();
    back.next().is_some_and(|c| matches!(c, '-' | '\u{2010}' | '\u{ad}'))
        && back.next().is_some_and(char::is_alphabetic)
}

/// How far into a page from its top or bottom edge a running header or footer sits, as a share of the page's height.
/// A LaTeX book's header sits about 14% down; a body line this near the edge never repeats on the pages around.
const BAND: f32 = 0.15;

/// How many pages either side a running header or footer is looked for on: two, as a book's left and right pages
/// carry different ones.
pub const AROUND: usize = 2;

/// The lines of `glyphs`, each its first and last glyph, in the order the page draws them.
pub(crate) fn lines(glyphs: &[PageGlyph]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for n in 1..=glyphs.len() {
        if n == glyphs.len() || new_line(&glyphs[n - 1], &glyphs[n]) {
            out.push((start, n - 1));
            start = n;
        }
    }
    out
}

/// A line's text with each run of digits as one `#`, so running heads that differ only in their numbers read the same
/// ("38 3 Shallow neural networks" and "40 3 Shallow neural networks").
fn masked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

/// A line in the top or bottom band of a page: its first and last glyph, its masked text, its middle and its height.
struct Banded {
    span: (usize, usize),
    text: String,
    middle: f32,
    tall: f32,
}

fn banded(page: Page<'_>) -> Vec<Banded> {
    if page.height <= 0. {
        return Vec::new();
    }
    lines(page.glyphs)
        .into_iter()
        .filter_map(|(first, last)| {
            let ink = line_boxes(page.glyphs, first, last);
            let top = ink.iter().map(|line| line[1]).fold(f32::MAX, f32::min);
            let bottom = ink.iter().map(|line| line[3]).fold(f32::MIN, f32::max);
            let middle = (top + bottom) / 2.;
            if middle > page.height * BAND && middle < page.height * (1. - BAND) {
                return None;
            }
            let text = masked(&text_between(page.glyphs, first, last));
            (!text.is_empty()).then_some(Banded {
                span: (first, last),
                text,
                middle,
                tall: (bottom - top).max(1.),
            })
        })
        .collect()
}

/// The running headers and footers of page `at`, each its first and last glyph; `page` gives any page. A line is one
/// when it sits in the page's top or bottom band and a page up to `AROUND` either side has a line of the same text,
/// numbers aside, at about the same height. A line on one page alone is never one.
pub fn running_lines<'a>(at: usize, page: impl Fn(usize) -> Page<'a>) -> Vec<(usize, usize)> {
    let own = banded(page(at));
    if own.is_empty() {
        return Vec::new();
    }
    let around: Vec<Banded> = (at.saturating_sub(AROUND)..=at + AROUND)
        .filter(|&other| other != at)
        .flat_map(|other| banded(page(other)))
        .collect();
    own.into_iter()
        .filter(|line| {
            around
                .iter()
                .any(|other| other.text == line.text && (other.middle - line.middle).abs() <= line.tall.max(other.tall))
        })
        .map(|line| line.span)
        .collect()
}

/// The text from glyph `first` to glyph `last` as `text_between` gives it, leaving out the lines `dropped` (in page
/// order).
pub(crate) fn text_without(glyphs: &[PageGlyph], first: usize, last: usize, dropped: &[(usize, usize)]) -> String {
    let mut parts = Vec::new();
    let mut start = first;
    for &(from, to) in dropped {
        if to < start || from > last {
            continue;
        }
        if from > start {
            parts.push(text_between(glyphs, start, from - 1));
        }
        start = to + 1;
    }
    if start <= last {
        parts.push(text_between(glyphs, start, last));
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" ")
}

/// The text of the selection from `a` to `b` (either order) in reading order, each page's as `text_between` gives it;
/// `page` gives a page's glyphs. A selection over pages leaves out their running headers and footers
/// (`running_lines`), which sit between one page's text and the next. Pages join with a space, as lines do, except a
/// word broken by a hyphen at the end of one page that goes on in lower case on the next, which joins whole ("gener-"
/// and "alize", "generalize"). Each page contributes its selected blocks in reading order.
pub fn text_across<'a>(a: Mark, b: Mark, page: impl Fn(usize) -> Page<'a>) -> String {
    let (from, to) = crate::pdf_blocks::ordered(a, b, |n| page(n).blocks);
    let mut out = String::new();
    // Where in `out` a broken word's hyphen is, while the pages after it have no body text to go on at.
    let mut open: Option<usize> = None;
    for at in from.page..=to.page {
        let leaf = page(at);
        let on = leaf.glyphs;
        let runs = crate::pdf_blocks::runs_on(from, to, at, on.len(), leaf.blocks);
        if runs.is_empty() {
            continue;
        }
        let dropped = if from.page == to.page {
            Vec::new()
        } else {
            running_lines(at, &page)
        };
        // A word broken at the end of what came before goes on at the first body line of the first page that has one,
        // which a header, a figure or a caption may precede.
        let hyphen = open.take().or_else(|| {
            let end = out.chars().next_back().filter(|_| broken(&out))?;
            Some(out.len() - end.len_utf8())
        });
        let resume = hyphen.map(|_| resumes(page(at), &dropped));
        if let (Some(hyphen), Some(Resume::Word(word_first, word_last))) = (hyphen, resume)
            && runs
                .iter()
                .any(|&(first, last)| word_first >= first && word_last <= last)
        {
            let mut apart = dropped.clone();
            apart.push((word_first, word_last));
            apart.sort_unstable();
            let text = crate::pdf_blocks::runs_text(on, &runs, &apart);
            let end = hyphen + out[hyphen..].chars().next().map_or(0, char::len_utf8);
            out.replace_range(hyphen..end, &text_between(on, word_first, word_last));
            if !text.is_empty() {
                out.push(' ');
                out.push_str(&text);
            }
            continue;
        }
        let text = crate::pdf_blocks::runs_text(on, &runs, &dropped);
        if text.is_empty() {
            open = hyphen;
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&text);
        if resume == Some(Resume::Nothing) {
            open = hyphen;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of glyphs, one per character, 10 px wide each, starting at `left`, its top at `top`, 12 px tall and to
    /// the em. A space leaves a 10 px gap.
    fn line(text: &str, left: f32, top: f32) -> Vec<PageGlyph> {
        text.chars()
            .enumerate()
            .filter(|(_, c)| *c != ' ')
            .map(|(n, c)| {
                let x = left + n as f32 * 10.;
                PageGlyph {
                    text: c.to_string(),
                    rect: [x, top, x + 10., top + 12.],
                    em: 12.,
                }
            })
            .collect()
    }

    fn page() -> Vec<PageGlyph> {
        let mut glyphs = line("Shallow nets", 0., 0.);
        glyphs.extend(line("are wide", 0., 20.));
        glyphs
    }

    #[test]
    fn a_point_on_a_glyph_finds_it_and_a_point_beside_the_line_finds_its_nearest_glyph() {
        let glyphs = page();
        assert_eq!(glyph_at(&glyphs, 5., 5.), Some(0));
        assert_eq!(glyphs[glyph_at(&glyphs, 15., 25.).unwrap()].text, "r");
        // Right of the first line's end: its last glyph, not the line below.
        assert_eq!(glyphs[glyph_at(&glyphs, 400., 6.).unwrap()].text, "s");
        assert_eq!(glyph_at(&[], 1., 1.), None);
    }

    #[test]
    fn the_text_between_two_glyphs_keeps_word_and_line_breaks_as_single_spaces() {
        let glyphs = page();
        let last = glyphs.len() - 1;
        assert_eq!(text_between(&glyphs, 0, last), "Shallow nets are wide");
        assert_eq!(text_between(&glyphs, last, 0), "Shallow nets are wide");
        assert_eq!(text_between(&glyphs, 0, 6), "Shallow");
    }

    #[test]
    fn a_selection_over_two_lines_tints_one_box_per_line() {
        let glyphs = page();
        // Glyph 7 is the "n" of "nets": the space has no glyph.
        let boxes = line_boxes(&glyphs, 7, glyphs.len() - 1);
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0], [80., 0., 120., 12.]);
        assert_eq!(boxes[1], [0., 20., 80., 32.]);
    }

    #[test]
    fn a_comma_below_drawn_as_its_own_glyph_joins_its_line_and_is_tinted_once() {
        // "Oneaţă": the comma under the t is a glyph of its own, low in the line, over the t.
        let mut glyphs = line("Oneat", 0., 0.);
        glyphs.push(PageGlyph {
            text: "\u{326}".into(),
            rect: [42., 8., 47., 14.],
            em: 12.,
        });
        glyphs.extend(line("a", 50., 0.));
        let boxes = line_boxes(&glyphs, 0, glyphs.len() - 1);
        assert_eq!(boxes, vec![[0., 0., 60., 14.]]);
    }

    /// How tall the test pages are: 800 px, so their top and bottom bands end 120 px in.
    const TALL: f32 = 800.;

    /// Pages of lines, each line `line`'s glyphs, 20 px apart from 200 px down (clear of the bands).
    fn pages(texts: &[&[&str]]) -> Vec<Vec<PageGlyph>> {
        texts
            .iter()
            .map(|lines| {
                lines
                    .iter()
                    .enumerate()
                    .flat_map(|(n, text)| line(text, 0., 200. + n as f32 * 20.))
                    .collect()
            })
            .collect()
    }

    /// Pages of lines, each at its own height.
    fn placed(texts: &[&[(&str, f32)]]) -> Vec<Vec<PageGlyph>> {
        texts
            .iter()
            .map(|lines| lines.iter().flat_map(|(text, top)| line(text, 0., *top)).collect())
            .collect()
    }

    /// Page `n` of `book`, none past its end.
    fn leaf<'a>(book: &'a [Vec<PageGlyph>]) -> impl Fn(usize) -> Page<'a> + 'a {
        move |n| Page {
            blocks: None,
            glyphs: book.get(n).map_or(&[], Vec::as_slice),
            height: TALL,
            ink: &[],
        }
    }

    fn mark(page: usize, glyph: usize) -> Mark {
        Mark { page, glyph }
    }

    #[test]
    fn a_selection_across_a_page_break_takes_the_tail_of_one_page_and_the_head_of_the_next() {
        let book = pages(&[&["Shallow nets", "are wide"], &["and deep nets", "are narrow"]]);
        let text = |a, b| text_across(a, b, leaf(&book));
        // From the "a" of "are" on the first page to the "p" of "deep" on the second, dragged either way.
        assert_eq!(text(mark(0, 11), mark(1, 6)), "are wide and deep");
        assert_eq!(text(mark(1, 6), mark(0, 11)), "are wide and deep");
        // Each page tints its own share: the first from "are" to its end, the second from its start to "deep".
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 0, book[0].len()), Some((11, 17)));
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 1, book[1].len()), Some((0, 6)));
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 2, 9), None);
        assert_eq!(
            line_boxes(&book[1], 0, 6),
            [[0., 200., 80., 212.]],
            "the second page's first line, to the end of \"deep\""
        );
    }

    #[test]
    fn a_selection_over_three_pages_takes_the_whole_middle_page() {
        let book = pages(&[&["one two"], &["three four", "five"], &["six seven"]]);
        let (from, to) = (mark(0, 3), mark(2, 2));
        assert_eq!(text_across(from, to, leaf(&book)), "two three four five six");
        assert_eq!(span_on(from, to, 1, book[1].len()), Some((0, book[1].len() - 1)));
    }

    #[test]
    fn a_word_hyphenated_across_a_page_break_copies_whole() {
        let book = pages(&[&["models gener-"], &["alize well"]]);
        assert_eq!(text_across(mark(0, 0), mark(1, 4), leaf(&book)), "models generalize");
        // A capital after the break starts a name: the hyphen stays and the pages part with a space.
        let name = pages(&[&["pre-"], &["Bayesian"]]);
        assert_eq!(text_across(mark(0, 0), mark(1, 7), leaf(&name)), "pre- Bayesian");
    }

    #[test]
    fn a_selection_across_a_spread_reads_the_left_page_then_the_right() {
        // Pages 2 and 3 of a book (from 0: 1 and 2) face each other; dragged from the right page back to the left.
        let book = pages(&[&["title"], &["left page ends"], &["right page starts"]]);
        let text = text_across(mark(2, 4), mark(1, 4), leaf(&book));
        assert_eq!(text, "page ends right");
    }

    #[test]
    fn a_selection_on_one_page_reads_as_before() {
        let glyphs = page();
        let single = pages(&[&["Shallow nets", "are wide"]]);
        let last = glyphs.len() - 1;
        assert_eq!(
            text_across(mark(0, 0), mark(0, last), leaf(&single)),
            text_between(&glyphs, 0, last)
        );
        assert_eq!(span_on(mark(0, 7), mark(0, 3), 0, glyphs.len()), Some((3, 7)));
    }

    /// Five pages of a book: each opens with a running header (the left pages' with the page and chapter numbers
    /// first, the right pages' with the section and page numbers), and closes with a running footer that alternates
    /// too. `body` gives each page's text, between them.
    fn book_of(body: [&[&str]; 5]) -> Vec<Vec<PageGlyph>> {
        let pages: Vec<Vec<(String, f32)>> = body
            .iter()
            .enumerate()
            .map(|(n, lines)| {
                let number = 38 + n;
                let (header, footer) = if n % 2 == 0 {
                    (
                        format!("{number} 3 Shallow neural networks"),
                        "Draft: send errata to the author.",
                    )
                } else {
                    (
                        format!("3.{} Universal approximation {number}", n / 2 + 1),
                        "Subject to a license.",
                    )
                };
                let mut placed = vec![(header, 108.)];
                placed.extend(
                    lines
                        .iter()
                        .enumerate()
                        .map(|(row, text)| (text.to_string(), 200. + row as f32 * 20.)),
                );
                placed.push((footer.to_string(), 715.));
                placed
            })
            .collect();
        pages
            .iter()
            .map(|lines| lines.iter().flat_map(|(text, top)| line(text, 0., *top)).collect())
            .collect()
    }

    /// The text of each line of `page` that `running_lines` finds.
    fn running_texts(book: &[Vec<PageGlyph>], page: usize) -> Vec<String> {
        running_lines(page, leaf(book))
            .into_iter()
            .map(|(first, last)| text_between(&book[page], first, last))
            .collect()
    }

    #[test]
    fn a_header_and_footer_that_the_pages_around_repeat_numbers_aside_are_running_ones() {
        let book = book_of([&["one"], &["two"], &["three"], &["four"], &["five"]]);
        // "40 3 Shallow neural networks" is "38 3 …" two pages back; the right pages' header and footer differ
        // from the left pages', so each matches the page two away.
        assert_eq!(
            running_texts(&book, 2),
            ["40 3 Shallow neural networks", "Draft: send errata to the author."]
        );
        assert_eq!(
            running_texts(&book, 1),
            ["3.1 Universal approximation 39", "Subject to a license."]
        );
        assert_eq!(running_texts(&book, 4).len(), 2, "the last page looks back");
        assert_eq!(
            masked("3.12 Universal approximation 140"),
            "#.# Universal approximation #"
        );
    }

    #[test]
    fn a_line_near_the_edge_on_one_page_alone_is_not_a_running_one() {
        // A caption at the bottom of one page, a title at the top of another: no page around repeats them.
        let book = placed(&[
            &[("Chapter 3", 60.), ("Figure 3.1 A shallow network.", 715.)],
            &[("Shallow networks", 60.)],
            &[("are wide", 60.)],
        ]);
        assert!(running_texts(&book, 0).is_empty());
        assert!(running_texts(&book, 1).is_empty());
        // The same words at another height are not the same line; nor is a repeated line in the middle of the page.
        let moved = placed(&[
            &[("Notes", 60.), ("Same words", 400.)],
            &[("Notes", 715.), ("Same words", 400.)],
        ]);
        assert!(running_texts(&moved, 0).is_empty());
        // One page alone never has any.
        let alone = placed(&[&[("Draft: send errata to the author.", 715.)]]);
        assert!(running_texts(&alone, 0).is_empty());
    }

    #[test]
    fn a_copy_across_pages_leaves_out_the_running_header_and_footer_between_them_and_joins_the_hyphenated_word() {
        let book = book_of([
            &["one"],
            &["two"],
            &["Shallow networks can approximate", "any function, but deep ones gener-"],
            &["alize better with fewer", "parameters."],
            &["five"],
        ]);
        let start = book[2].iter().position(|glyph| glyph.text == "S").unwrap();
        // To the end of the page, its footer included.
        let end = book[3].len() - 1;
        assert_eq!(
            text_across(mark(2, start), mark(3, end), leaf(&book)),
            "Shallow networks can approximate any function, but deep ones generalize better with fewer parameters."
        );
    }

    #[test]
    fn a_selection_inside_a_running_header_still_copies_it() {
        let book = book_of([&["one"], &["two"], &["three"], &["four"], &["five"]]);
        let header = running_lines(2, leaf(&book))[0];
        assert_eq!(
            text_across(mark(2, header.0), mark(2, header.1), leaf(&book)),
            "40 3 Shallow neural networks"
        );
        // From the header down into the page's text, on one page: all of it.
        let three = header.1 + 1;
        assert_eq!(book[2][three].text, "t");
        assert_eq!(
            text_across(mark(2, 0), mark(2, three + 4), leaf(&book)),
            "40 3 Shallow neural networks three"
        );
    }

    #[test]
    fn a_point_in_a_links_box_finds_the_link_and_a_point_outside_none() {
        use super::super::pdf::LinkTarget;
        let links = [PageLink {
            rect: [10., 20., 110., 32.],
            target: LinkTarget::Page(73),
            lands: None,
        }];
        assert_eq!(
            link_at(&links, 50., 25.).map(|link| &link.target),
            Some(&LinkTarget::Page(73))
        );
        assert_eq!(link_at(&links, 50., 40.), None);
    }

    #[test]
    fn a_spread_is_page_one_alone_then_each_even_page_with_the_odd_one_after() {
        assert_eq!(shown_with(1, true), (1, 1));
        assert_eq!(shown_with(14, true), (14, 2));
        assert_eq!(shown_with(15, true), (14, 2));
        assert_eq!(shown_with(15, false), (15, 1));
        assert_eq!(turned(1, 1, true, 760), 2);
        assert_eq!(turned(15, 1, true, 760), 16);
        assert_eq!(turned(16, -1, true, 760), 14);
        assert_eq!(turned(2, -1, true, 760), 1);
        assert_eq!(turned(1, -1, true, 760), 1);
        assert_eq!(turned(760, 1, true, 760), 760);
        assert_eq!(turned(15, 1, false, 760), 16);
        assert_eq!(turned(15, -1, false, 760), 14);
    }
}
