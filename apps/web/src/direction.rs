//! Which way a message reads. A message whose first letter is from a right-to-left script (Arabic, Hebrew, Syriac,
//! Thaana, N'Ko) aligns right, as a browser's `dir="auto"` does for an element: the first strong character decides.
//!
//! GPUI already shapes right-to-left runs within a line, so the letters join and read right to left. What it has no
//! notion of is a paragraph's base direction, so every line would align left. The app decides per message, not per
//! paragraph: gpui-base's Markdown view has no per-paragraph direction yet (README.md, "What is left"). A
//! right-to-left paragraph that wraps still breaks at the wrong place: GPUI wraps glyphs in display order.

/// Whether `text` reads right to left: its first strong character, skipping digits, punctuation, spaces and
/// Markdown marks, is from a right-to-left script. Text with no letters reads left to right.
pub fn right_to_left(text: &str) -> bool {
    text.chars()
        .find_map(|c| {
            if rtl(c) {
                Some(true)
            } else if c.is_alphabetic() {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

/// The right-to-left scripts' blocks: Hebrew through Arabic Extended-A (Hebrew, Arabic, Syriac, Thaana, N'Ko,
/// Samaritan, Mandaic), their presentation forms, and the supplementary right-to-left planes' blocks.
fn rtl(c: char) -> bool {
    matches!(u32::from(c),
        0x0590..=0x08FF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x10800..=0x10FFF
            | 0x1E800..=0x1EFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_decides() {
        assert!(right_to_left("مرحبا بالعالم"));
        assert!(right_to_left("שלום עולם"));
        // Markdown marks, digits and punctuation come before the first letter.
        assert!(right_to_left("**1.** — مرحبا, hello"));
        assert!(right_to_left("> # שלום"));
        assert!(!right_to_left("Hello مرحبا"));
        assert!(!right_to_left("Привет"));
        assert!(!right_to_left("नमस्ते"));
        assert!(!right_to_left("中文"));
    }

    #[test]
    fn text_with_no_letters_reads_left_to_right() {
        assert!(!right_to_left(""));
        assert!(!right_to_left("123 … !"));
    }
}
