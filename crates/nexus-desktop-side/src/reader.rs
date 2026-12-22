//! The PDF reader's selection on a page: which glyph a point falls on, the text between two glyphs, and the boxes to
//! tint; which link a point falls on; and which pages show together. Glyphs come from `pdf.rs` in the order the page
//! draws them, with boxes in any one unit (the page's logical pixels, or its points).

use super::pdf::{PageGlyph, PageLink};

/// Whether the PDF reader (selection, links, zoom, the scrolling canvas) is on: in builds from source (`cargo run`,
/// local builds), not yet in released builds, which keep the one-page preview.
pub fn enabled() -> bool {
    !crate::services::channel::RELEASE_BUILD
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

    #[test]
    fn the_reader_is_on_in_builds_from_source() {
        assert!(enabled());
    }
}
