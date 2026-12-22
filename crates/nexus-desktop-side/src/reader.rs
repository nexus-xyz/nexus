//! The PDF reader's selection: which glyph a point falls on, the text between two glyphs, and the boxes to tint, on a
//! page and across pages; which link a point falls on; and which pages show together. Glyphs come from `pdf.rs` in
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
fn new_line(glyph: &PageGlyph, next: &PageGlyph) -> bool {
    next.rect[1] > glyph.rect[1] + height(glyph) * 0.5 || next.rect[3] < glyph.rect[1]
}

/// The text from glyph `a` to glyph `b` (either order), with a space where words or lines part, whitespace collapsed.
/// Words part where the gap from one glyph's ink to the next glyph is over 0.15 em: a word space is about a third of
/// an em (TeX's shrinks to 0.22), the bearings between two letters of a word under a tenth.
pub fn text_between(glyphs: &[PageGlyph], a: usize, b: usize) -> String {
    let (start, end) = (a.min(b), a.max(b).min(glyphs.len().saturating_sub(1)));
    let mut out = String::new();
    for n in start..=end {
        let Some(glyph) = glyphs.get(n) else { break };
        if n > start {
            let before = &glyphs[n - 1];
            let gap = glyph.rect[0] - before.rect[2];
            if new_line(before, glyph) || gap > before.em.max(1.) * 0.15 {
                out.push(' ');
            }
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
        match (boxes.last_mut(), last) {
            (Some(line), Some(before)) if !new_line(before, glyph) => {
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

/// The text of the selection from `a` to `b` (either order) in reading order, each page's as `text_between` gives it;
/// `glyphs` gives a page's. Pages join with a space, as lines do, except a word broken by a hyphen at the end of one
/// page that goes on in lower case on the next, which joins whole ("gener-" and "alize", "generalize").
pub fn text_across<'a>(a: Mark, b: Mark, glyphs: impl Fn(usize) -> &'a [PageGlyph]) -> String {
    let (from, to) = (a.min(b), a.max(b));
    let mut out = String::new();
    for page in from.page..=to.page {
        let on = glyphs(page);
        let Some((first, last)) = span_on(from, to, page, on.len()) else {
            continue;
        };
        let text = text_between(on, first, last);
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let mut back = out.chars().rev();
            let hyphen = back.next().filter(|c| matches!(c, '-' | '\u{2010}' | '\u{ad}'));
            let broken = back.next().is_some_and(char::is_alphabetic);
            match hyphen {
                Some(hyphen) if broken && text.starts_with(char::is_lowercase) => {
                    out.truncate(out.len() - hyphen.len_utf8());
                }
                _ => out.push(' '),
            }
        }
        out.push_str(&text);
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

    /// Pages of lines, each line `line`'s glyphs, 20 px apart.
    fn pages(texts: &[&[&str]]) -> Vec<Vec<PageGlyph>> {
        texts
            .iter()
            .map(|lines| {
                lines
                    .iter()
                    .enumerate()
                    .flat_map(|(n, text)| line(text, 0., n as f32 * 20.))
                    .collect()
            })
            .collect()
    }

    fn mark(page: usize, glyph: usize) -> Mark {
        Mark { page, glyph }
    }

    #[test]
    fn a_selection_across_a_page_break_takes_the_tail_of_one_page_and_the_head_of_the_next() {
        let book = pages(&[&["Shallow nets", "are wide"], &["and deep nets", "are narrow"]]);
        let text = |a, b| text_across(a, b, |page| &book[page]);
        // From the "a" of "are" on the first page to the "p" of "deep" on the second, dragged either way.
        assert_eq!(text(mark(0, 11), mark(1, 6)), "are wide and deep");
        assert_eq!(text(mark(1, 6), mark(0, 11)), "are wide and deep");
        // Each page tints its own share: the first from "are" to its end, the second from its start to "deep".
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 0, book[0].len()), Some((11, 17)));
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 1, book[1].len()), Some((0, 6)));
        assert_eq!(span_on(mark(0, 11), mark(1, 6), 2, 9), None);
        assert_eq!(
            line_boxes(&book[1], 0, 6),
            [[0., 0., 80., 12.]],
            "the second page's first line, to the end of \"deep\""
        );
    }

    #[test]
    fn a_selection_over_three_pages_takes_the_whole_middle_page() {
        let book = pages(&[&["one two"], &["three four", "five"], &["six seven"]]);
        let (from, to) = (mark(0, 3), mark(2, 2));
        assert_eq!(text_across(from, to, |page| &book[page]), "two three four five six");
        assert_eq!(span_on(from, to, 1, book[1].len()), Some((0, book[1].len() - 1)));
    }

    #[test]
    fn a_word_hyphenated_across_a_page_break_copies_whole() {
        let book = pages(&[&["models gener-"], &["alize well"]]);
        assert_eq!(
            text_across(mark(0, 0), mark(1, 4), |page| &book[page]),
            "models generalize"
        );
        // A capital after the break starts a name: the hyphen stays and the pages part with a space.
        let name = pages(&[&["pre-"], &["Bayesian"]]);
        assert_eq!(text_across(mark(0, 0), mark(1, 7), |page| &name[page]), "pre- Bayesian");
    }

    #[test]
    fn a_selection_across_a_spread_reads_the_left_page_then_the_right() {
        // Pages 2 and 3 of a book (from 0: 1 and 2) face each other; dragged from the right page back to the left.
        let book = pages(&[&["title"], &["left page ends"], &["right page starts"]]);
        let text = text_across(mark(2, 4), mark(1, 4), |page| &book[page]);
        assert_eq!(text, "page ends right");
    }

    #[test]
    fn a_selection_on_one_page_reads_as_before() {
        let glyphs = page();
        let single = pages(&[&["Shallow nets", "are wide"]]);
        let last = glyphs.len() - 1;
        assert_eq!(
            text_across(mark(0, 0), mark(0, last), |_| &single[0]),
            text_between(&glyphs, 0, last)
        );
        assert_eq!(span_on(mark(0, 7), mark(0, 3), 0, glyphs.len()), Some((3, 7)));
    }

    #[test]
    fn a_point_in_a_links_box_finds_the_link_and_a_point_outside_none() {
        use super::super::pdf::LinkTarget;
        let links = [PageLink {
            rect: [10., 20., 110., 32.],
            target: LinkTarget::Page(73),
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
