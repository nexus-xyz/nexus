//! Measure PDF word gaps from the advance of one glyph to the origin of the next.

use crate::pdf::PageGlyph;
use hayro::hayro_interpret::kurbo::{Affine, Point};

/// PROVISIONAL. Poppler's 0.1 em cutoff separates tight justified spaces from small adjustments between letters.
const WORD_GAP_EM: f32 = 0.1;

/// PROVISIONAL. Keep the full ink of wide signs such as radicals beyond this overhang in em.
const OVERHANG_EM: f64 = 0.25;

/// PROVISIONAL. Ignore suspect widths above two em. Font widths use thousandths of an em.
const MOST_ADVANCE: f32 = 2000.;

pub(crate) fn spaced(glyph: &PageGlyph, next: &PageGlyph) -> bool {
    next.rect[0] - glyph.rect[2] > glyph.em.max(1.) * WORD_GAP_EM
}

pub(crate) fn box_right(ink_right: f64, advance_end: Option<f64>, em: f64) -> f64 {
    match advance_end {
        Some(end) if ink_right - end <= OVERHANG_EM * em => end,
        _ => ink_right,
    }
}

/// Return the advance's end in page coordinates for level, left-to-right text.
pub(crate) fn advance_end(place: Affine, advance: Option<f32>) -> Option<f64> {
    let advance = advance.filter(|a| a.is_finite() && *a > 0. && *a <= MOST_ADVANCE)?;
    let [a, b, _, _, _, _] = place.as_coeffs();
    // Allow rounding in the baseline direction and any slant perpendicular to it.
    if !(a > 0. && b.abs() <= a * 1e-3) {
        return None;
    }
    let origin = (place * Point::ZERO).x;
    let end = (place * Point::new(f64::from(advance), 0.)).x;
    (end > origin).then_some(end)
}

#[cfg(test)]
#[path = "pdf_words_tests.rs"]
mod tests;
