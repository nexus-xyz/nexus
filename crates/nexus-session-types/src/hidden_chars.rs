//! Characters that show nothing. In what a person approves they make the text read differently from what runs, so an
//! approval writes them out ([`show_hidden`]). A link's prompt takes them out (`nexus_desktop_core::prompt_link`).

use std::borrow::Cow;

/// Characters that show nothing or change the order the others show in, and control characters other than the tab and
/// the line break.
fn invisible(c: char) -> bool {
    matches!(c as u32,
        0x00..=0x08 | 0x0B..=0x1F | 0x7F..=0x9F
        | 0xAD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F
        | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB | 0x1D173..=0x1D17A
        | 0xE000..=0xF8FF | 0xE0000..=0xE0FFF | 0xF0000..=0x10FFFF)
}

/// Roughly `\p{Extended_Pictographic}`: enough to keep a joined emoji whole.
fn pictograph(c: char) -> bool {
    matches!(c as u32, 0x2190..=0x2BFF | 0x1F000..=0x1FAFF | 0xA9 | 0xAE | 0x203C | 0x2049)
}

/// Each character of `text`, and whether it is hidden. The joints of an emoji are not: they show in it. Nor is the
/// return of a Windows line break.
pub fn marked(text: &str) -> impl Iterator<Item = (char, bool)> + '_ {
    let mut chars = text.chars().peekable();
    let mut before = None;
    std::iter::from_fn(move || {
        let c = chars.next()?;
        let shows = match c {
            '\r' => chars.peek() == Some(&'\n'),
            '\u{FE0F}' => before.is_some_and(pictograph),
            '\u{200D}' => {
                before.is_some_and(|b| pictograph(b) || b == '\u{FE0F}') && chars.peek().is_some_and(|&a| pictograph(a))
            }
            _ => false,
        };
        before = Some(c);
        Some((c, invisible(c) && !shows))
    })
}

/// Whether `text` holds a hidden character.
pub fn has_hidden(text: &str) -> bool {
    marked(text).any(|(_, hidden)| hidden)
}

/// `text` with each hidden character written out, as in `⟨U+202E⟩`.
pub fn show_hidden(text: &str) -> Cow<'_, str> {
    if !has_hidden(text) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::with_capacity(text.len() + 8);
    for (c, hidden) in marked(text) {
        if hidden {
            shown.push_str(&format!("⟨U+{:04X}⟩", c as u32));
        } else {
            shown.push(c);
        }
    }
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_written_out_and_what_shows_stays() {
        for (text, shown) in [
            ("rm \u{202E}txt.sh", "rm ⟨U+202E⟩txt.sh"),
            (
                "a\u{200B}b\u{7}c\u{E0041}d\u{E000}",
                "a⟨U+200B⟩b⟨U+0007⟩c⟨U+E0041⟩d⟨U+E000⟩",
            ),
            // A return moves the line's start, so it can cover what came before.
            ("one\rtwo\r\n", "one⟨U+000D⟩two\r\n"),
            ("a\u{200D}b", "a⟨U+200D⟩b"),
            ("\tone\ntwo é 漢", "\tone\ntwo é 漢"),
            (
                "👩\u{200D}💻 ❤\u{FE0F}\u{200D}🔥 👩🏽\u{200D}💻",
                "👩\u{200D}💻 ❤\u{FE0F}\u{200D}🔥 👩🏽\u{200D}💻",
            ),
        ] {
            assert_eq!(show_hidden(text), shown);
        }
    }
}
