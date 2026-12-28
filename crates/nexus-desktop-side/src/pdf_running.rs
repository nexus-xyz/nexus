//! Running headers and footers can share a line with text unique to the first page.
//! Match the repeated pieces separately when the whole line differs.

use std::borrow::Cow;

use crate::pdf::PageGlyph;
use crate::reader::{self, AROUND, Page};

/// How far into a page from its top or bottom edge a running header or footer sits, as a share of the page's height.
/// A LaTeX book's header sits about 14% down; a body line this near the edge never repeats on the pages around.
pub(crate) const BAND: f32 = 0.15;

/// PROVISIONAL: a gap wider than this many ems separates pieces. A word space is about a third of an em.
pub(crate) const PIECE_GAP_EM: f32 = 1.5;
/// PROVISIONAL: a jump this far back in ems starts a piece drawn out of order.
const BACK_EM: f32 = 0.5;
/// PROVISIONAL: this many letters make a line distinctive enough to match anywhere along the same edge.
const LONG_LETTERS: usize = 12;

/// A line's text with each run of digits as one `#`, so running heads that differ only in their numbers read the same
/// ("38 3 Shallow neural networks" and "40 3 Shallow neural networks").
pub(crate) fn masked(text: &str) -> String {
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

struct Piece {
    span: (usize, usize),
    text: String,
    middle: f32,
    tall: f32,
    bottom: bool,
    left: f32,
    right: f32,
}

struct Banded {
    whole: Piece,
    pieces: Vec<Piece>,
}

// A span within one draw-order line has exactly one line box.
fn piece(
    glyphs: &[PageGlyph],
    first: usize,
    last: usize,
    [left, top, right, base]: [f32; 4],
    bottom: bool,
) -> Option<Piece> {
    let text = masked(&reader::text_between(glyphs, first, last));
    (!text.is_empty()).then_some(Piece {
        span: (first, last),
        text,
        middle: (top + base) / 2.,
        bottom,
        tall: (base - top).max(1.),
        left,
        right,
    })
}

fn parts(glyph: &PageGlyph, next: &PageGlyph) -> bool {
    let em = glyph.em.max(1.);
    next.rect[0] - glyph.rect[2] > PIECE_GAP_EM * em || next.rect[0] < glyph.rect[0] - BACK_EM * em
}

fn pieces(glyphs: &[PageGlyph], first: usize, last: usize, bottom: bool) -> Vec<Piece> {
    let mut start = first;
    let mut out = Vec::new();
    for n in first + 1..=last + 1 {
        if n > last || parts(&glyphs[n - 1], &glyphs[n]) {
            let bounds = reader::line_boxes(glyphs, start, n - 1)[0];
            if let Some(part) = piece(glyphs, start, n - 1, bounds, bottom) {
                out.push(part);
            }
            start = n;
        }
    }
    out
}

fn banded(page: Page<'_>) -> Vec<Banded> {
    if page.height <= 0. {
        return Vec::new();
    }
    reader::lines(page.glyphs)
        .into_iter()
        .filter_map(|(first, last)| {
            let bounds = reader::line_boxes(page.glyphs, first, last)[0];
            let middle = (bounds[1] + bounds[3]) / 2.;
            if middle > page.height * BAND && middle < page.height * (1. - BAND) {
                return None;
            }
            let bottom = middle > page.height * 0.5;
            Some(Banded {
                whole: piece(page.glyphs, first, last, bounds, bottom)?,
                pieces: pieces(page.glyphs, first, last, bottom),
            })
        })
        .collect()
}

fn same_line(a: &Piece, b: &Piece) -> bool {
    a.text == b.text && (a.middle - b.middle).abs() <= a.tall.max(b.tall)
}

/// Treat trailing identifiers such as a table's `.t#` and a figure's `.g#` as the same suffix.
fn stem(text: &str) -> Cow<'_, str> {
    if let Some(prefix) = text.strip_suffix('#')
        && let Some(pos) = prefix.rfind(['.', '/', '-', '_'])
    {
        let id = &prefix[pos + 1..];
        if (1..=3).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Cow::Owned(format!("{}*#", &prefix[..=pos]));
        }
    }
    Cow::Borrowed(text)
}

fn long(piece: &Piece) -> bool {
    piece
        .text
        .chars()
        .filter(|c| c.is_alphabetic())
        .take(LONG_LETTERS)
        .count()
        == LONG_LETTERS
}

// A stamp follows its figure or table, so its height can change between pages.
fn alike(a: &Piece, b: &Piece) -> bool {
    same_line(a, b) || (a.bottom == b.bottom && long(a) && long(b) && stem(&a.text) == stem(&b.text))
}

fn same_piece(a: &Piece, b: &Piece) -> bool {
    alike(a, b) && a.left < b.right && b.left < a.right
}

/// Merge adjacent spans in draw order so `resumes` can skip a complete header.
fn coalesced(spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (first, last) in spans {
        if let Some((_, end)) = merged.last_mut()
            && first <= *end + 1
        {
            *end = (*end).max(last);
        } else {
            merged.push((first, last));
        }
    }
    merged
}

/// Inclusive glyph spans repeated near a page edge within `AROUND` pages, ignoring changes in numbers.
/// Whole lines can alternate sides. Individual pieces must overlap horizontally.
pub fn running_lines<'a>(at: usize, page: impl Fn(usize) -> Page<'a>) -> Vec<(usize, usize)> {
    let own = banded(page(at));
    if own.is_empty() {
        return Vec::new();
    }
    let around: Vec<Banded> = (at.saturating_sub(AROUND)..=at.saturating_add(AROUND))
        .filter(|&other| other != at)
        .flat_map(|other| banded(page(other)))
        .collect();
    let mut spans = Vec::new();
    for line in own {
        if around.iter().any(|other| alike(&line.whole, &other.whole)) {
            spans.push(line.whole.span);
        } else if line.pieces.len() >= 2 {
            for part in line.pieces {
                if around
                    .iter()
                    .flat_map(|other| &other.pieces)
                    .any(|other| same_piece(&part, other))
                {
                    spans.push(part.span);
                }
            }
        }
    }
    coalesced(spans)
}

#[cfg(test)]
#[path = "pdf_running_tests.rs"]
mod tests;
