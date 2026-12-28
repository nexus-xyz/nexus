//! TeX can draw a spacing accent and its letter separately at the same position.

use super::PageGlyph;
use unicode_normalization::UnicodeNormalization;

/// PROVISIONAL: minimum share of the narrower glyph covered by both boxes.
const OVERLAP: f32 = 0.5;

fn combining(text: &str) -> Option<char> {
    Some(match text {
        "¨" => '\u{0308}',
        "´" => '\u{0301}',
        "`" => '\u{0300}',
        "ˆ" => '\u{0302}',
        "˜" => '\u{0303}',
        "¯" => '\u{0304}',
        "˘" => '\u{0306}',
        "˙" => '\u{0307}',
        "˚" => '\u{030a}',
        "¸" => '\u{0327}',
        "˛" => '\u{0328}',
        "ˇ" => '\u{030c}',
        "˝" => '\u{030b}',
        _ => return None,
    })
}

fn overlapping_letter(accent: &PageGlyph, letter: &PageGlyph) -> Option<char> {
    let [left, top, right, bottom] = accent.rect;
    let [x0, y0, x1, y1] = letter.rect;
    let width = (right - left).min(x1 - x0);
    if width <= 0.0 || bottom.min(y1) <= top.max(y0) || right.min(x1) - left.max(x0) < OVERLAP * width {
        return None;
    }
    let mut chars = letter.text.chars();
    let base = chars.next()?;
    if chars.next().is_some() || !base.is_alphabetic() {
        return None;
    }
    Some(match base {
        'ı' => 'i',
        'ȷ' => 'j',
        _ => base,
    })
}

/// Keep the letter's box and drawing order. TeX usually draws the accent first.
pub(super) fn compose(glyphs: &mut Vec<PageGlyph>) {
    let mut removed = vec![false; glyphs.len()];
    for k in 0..glyphs.len() {
        let Some(mark) = combining(&glyphs[k].text) else {
            continue;
        };
        for j in [k + 1, k.wrapping_sub(1)] {
            if j >= glyphs.len() || removed[j] {
                continue;
            }
            if let Some(base) = overlapping_letter(&glyphs[k], &glyphs[j]) {
                glyphs[j].text = [base, mark].into_iter().nfc().collect();
                removed[k] = true;
                break;
            }
        }
    }
    let mut removed = removed.into_iter();
    glyphs.retain(|_| !removed.next().unwrap());
}

#[cfg(test)]
#[path = "pdf_accents_tests.rs"]
mod tests;
