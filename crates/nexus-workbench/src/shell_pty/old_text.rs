//! A shell's old output, made safe to show again above a new one ([`plain`]).

/// Ends what a program can have switched on in an app's terminal: the full screen, colors, a hidden cursor, mouse reports,
/// focus reports, marked pastes and the keypad's own keys. The end of the full screen moves the cursor to where it was
/// saved, so it is saved first: with no full screen it then stays.
pub(super) const MODES_OFF: &str =
    "\x1b7\x1b[?1049l\x1b[0m\x1b[?25h\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1006l\x1b[?2004l\x1b[?1l\x1b>";

/// The finals of the sequences that stay: colors, cursor moves, and erased or inserted text.
const STAYS: &[u8] = b"mABCDEFGHJKLMPX@`adef";

/// What `next` skips to the end of.
struct Bytes<'a> {
    all: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn next(&mut self) -> Option<u8> {
        let byte = self.all.get(self.at).copied();
        self.at += 1;
        byte
    }

    /// The bytes up to the first one that `ends` takes, and that one. None: the output stops before it.
    fn until(&mut self, ends: impl Fn(u8) -> bool) -> Option<(&'a [u8], u8)> {
        let rest = self.all.get(self.at..)?;
        let length = rest.iter().position(|byte| ends(*byte))?;
        self.at += length + 1;
        Some((&rest[..length], rest[length]))
    }

    /// The text of a string such as a title, which BEL or `ESC \` ends.
    fn string(&mut self) -> Option<&'a [u8]> {
        let (text, end) = self.until(|byte| matches!(byte, 0x07 | 0x1b))?;
        if end == 0x1b && self.all.get(self.at) == Some(&b'\\') {
            self.at += 1;
        }
        Some(text)
    }
}

/// `output` with its text, its colors and its cursor moves, and nothing that acts on the app that shows it:
///
/// - **No question.** An app's terminal answers one, for example where its cursor is. The new shell would get the answer
///   as if the person had typed it.
/// - **No full-screen program.** Its screen is not part of the text above a prompt.
/// - **No mode, title or bell.** The program that set one is gone.
pub(super) fn plain(output: &[u8]) -> Vec<u8> {
    let mut bytes = Bytes { all: output, at: 0 };
    let mut out = Vec::with_capacity(output.len());
    let mut full_screen = false;
    while let Some(byte) = bytes.next() {
        let from = bytes.at - 1;
        let stays = match byte {
            b'\r' | b'\n' | b'\t' | 0x08 => true,
            0x1b => {
                let Some(kind) = bytes.next() else { break };
                match kind {
                    b'[' => {
                        let Some((given, last)) = bytes.until(|byte| (0x40..=0x7e).contains(&byte)) else {
                            break;
                        };
                        let screen = given.strip_prefix(b"?").is_some_and(|modes| {
                            let mut modes = modes.split(|byte| *byte == b';');
                            modes.any(|mode| matches!(mode, b"1049" | b"1047" | b"47"))
                        });
                        match last {
                            b'h' if screen => full_screen = true,
                            b'l' if screen => {
                                // The start of the output is cut off: what came so far was the program's screen.
                                if !full_screen {
                                    out.clear();
                                }
                                full_screen = false;
                            }
                            _ => {}
                        }
                        let numbers = given.iter().all(|byte| matches!(byte, b'0'..=b';'));
                        numbers && STAYS.contains(&last)
                    }
                    // Only a link's text and address.
                    b']' => match bytes.string() {
                        Some(text) => text.starts_with(b"8;"),
                        None => break,
                    },
                    b'P' | b'X' | b'^' | b'_' => match bytes.string() {
                        Some(_) => false,
                        None => break,
                    },
                    // A saved cursor and its return, and a move one line up.
                    b'7' | b'8' | b'M' => true,
                    // A character set has one more byte.
                    0x20..=0x2f => {
                        if bytes.until(|byte| byte >= 0x30).is_none() {
                            break;
                        }
                        false
                    }
                    _ => false,
                }
            }
            // The one-character forms of the sequences above, U+0080 to U+009F.
            0xc2 if matches!(output.get(bytes.at), Some(0x80..=0x9f)) => {
                bytes.at += 1;
                false
            }
            0..0x20 | 0x7f => false,
            _ => true,
        };
        if stays && !full_screen {
            out.extend_from_slice(&output[from..bytes.at]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn old_output_keeps_its_text_and_colors_and_nothing_that_acts() {
        for (output, shown) in [
            (
                "$ ls\r\n\x1b[1;32mbin\x1b[0m\té\r\n",
                "$ ls\r\n\x1b[1;32mbin\x1b[0m\té\r\n",
            ),
            ("10%\x1b[3D\x1b[K20%\x08", "10%\x1b[3D\x1b[K20%\x08"),
            (
                "\x1b]8;;https://a.b\x1b\\link\x1b]8;;\x07",
                "\x1b]8;;https://a.b\x1b\\link\x1b]8;;\x07",
            ),
            // An app answers each of these.
            ("a\x1b[6n\x1b[c\x1b[>c\x1b[>q\x1b[?u\x1b[?2026$p\x05b", "ab"),
            ("a\x1b]11;?\x07\x1bP$qm\x1b\\\x1b]10;?\x1b\\b", "ab"),
            // Modes, a title, a bell, a character set, and a one-character CSI.
            ("a\x1b[?2004h\x1b[>4;1m\x1b]0;title\x07\x07\x1b(0\u{9b}b", "ab"),
            // A full-screen program: one that ended, one whose start is cut off, and one that still ran.
            ("a\x1b[?1049hscreen\x1b[?1049lb", "ab"),
            ("screen\x1b[?1049lb", "b"),
            ("a\x1b[?1049hscreen", "a"),
            // Cut off in the middle.
            ("a\x1b[3", "a"),
            ("a\x1b]0;tit", "a"),
            ("a\x1b", "a"),
        ] {
            assert_eq!(String::from_utf8_lossy(&plain(output.as_bytes())), shown, "{output:?}");
        }
    }
}
