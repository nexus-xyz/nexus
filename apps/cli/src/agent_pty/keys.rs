//! What the person types into Claude Code's terminal, as the run sees it on its way through. The run reads it for two
//! things: whether Claude's prompt box holds unsent text (a phone's message would mix with it), and whether the person
//! is answering an approval at the computer (the phone's answer then waits for theirs).
//!
//! It reads keys, not the screen, so it errs on the side of "the person is typing": a draft typed and then deleted
//! still counts until the person sends it, clears it (Ctrl-C) or sends another.

/// What one chunk of input held.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pressed {
    /// A key, not a terminal's answer to a query, a focus change or a mouse move.
    pub key: bool,
    /// A key that answers a dialog: Enter, a digit, Esc or Ctrl-C.
    pub decisive: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Parse {
    #[default]
    Ground,
    Esc,
    Csi,
    Ss3,
    /// OSC, DCS, APC, PM or SOS: a terminal's answer, until BEL or ST.
    Text,
    TextEsc,
    /// The raw bytes of an X10 mouse report.
    Mouse(u8),
}

/// The person's keys so far.
#[derive(Debug, Default)]
pub struct Keys {
    /// Claude's prompt box holds text the person has not sent.
    pub draft: bool,
    parse: Parse,
    params: Vec<u8>,
    /// Inside a bracketed paste from the person's own terminal.
    paste: bool,
    /// The last text byte, for `\` then Enter (a new line in Claude's box, not a send).
    last: Option<u8>,
}

impl Keys {
    /// Reads one chunk. `dialog`: Claude shows a dialog now, so the keys answer it and leave the prompt box alone.
    pub fn feed(&mut self, bytes: &[u8], dialog: bool) -> Pressed {
        let mut pressed = Pressed::default();
        let key = |pressed: &mut Pressed, decisive: bool| {
            pressed.key = true;
            pressed.decisive |= decisive;
        };
        for (at, &byte) in bytes.iter().enumerate() {
            match self.parse {
                Parse::Ground if self.paste && byte != 0x1b => self.text(byte, dialog),
                Parse::Ground => match byte {
                    0x1b if at + 1 == bytes.len() => key(&mut pressed, true),
                    0x1b => self.parse = Parse::Esc,
                    b'\r' | b'\n' => {
                        key(&mut pressed, true);
                        if self.last == Some(b'\\') {
                            self.text(byte, dialog);
                        } else {
                            self.sent(dialog);
                        }
                    }
                    0x03 => {
                        key(&mut pressed, true);
                        self.sent(dialog);
                    }
                    // Tab completes and Ctrl-R searches the history: both fill the box.
                    b'\t' | 0x12 => {
                        key(&mut pressed, false);
                        self.text(byte, dialog);
                    }
                    0x00..=0x1f | 0x7f => key(&mut pressed, false),
                    b'0'..=b'9' => {
                        key(&mut pressed, true);
                        self.text(byte, dialog);
                    }
                    _ => {
                        key(&mut pressed, false);
                        self.text(byte, dialog);
                    }
                },
                Parse::Esc => {
                    self.parse = match byte {
                        b'[' => {
                            self.params.clear();
                            Parse::Csi
                        }
                        b'O' => Parse::Ss3,
                        b']' | b'P' | b'_' | b'^' | b'X' => Parse::Text,
                        // Alt+Enter: a new line in Claude's box.
                        b'\r' => {
                            key(&mut pressed, false);
                            self.text(byte, dialog);
                            Parse::Ground
                        }
                        _ => {
                            key(&mut pressed, false);
                            Parse::Ground
                        }
                    }
                }
                Parse::Csi if (0x40..=0x7e).contains(&byte) => {
                    self.parse = Parse::Ground;
                    self.csi(byte, dialog, &mut pressed);
                }
                Parse::Csi => {
                    if self.params.len() < 32 {
                        self.params.push(byte);
                    }
                }
                Parse::Ss3 => {
                    self.parse = Parse::Ground;
                    match byte {
                        b'A' | b'B' => {
                            key(&mut pressed, false);
                            self.text(byte, dialog);
                        }
                        b'M' => {
                            key(&mut pressed, true);
                            self.sent(dialog);
                        }
                        _ => key(&mut pressed, false),
                    }
                }
                Parse::Text => match byte {
                    0x07 => self.parse = Parse::Ground,
                    0x1b => self.parse = Parse::TextEsc,
                    _ => {}
                },
                Parse::TextEsc => self.parse = if byte == b'\\' { Parse::Ground } else { Parse::Text },
                Parse::Mouse(left) => {
                    self.parse = if left > 1 {
                        Parse::Mouse(left - 1)
                    } else {
                        Parse::Ground
                    }
                }
            }
        }
        pressed
    }

    fn text(&mut self, byte: u8, dialog: bool) {
        self.last = Some(byte);
        if !dialog {
            self.draft = true;
        }
    }

    fn sent(&mut self, dialog: bool) {
        self.last = None;
        if !dialog {
            self.draft = false;
        }
    }

    fn csi(&mut self, last: u8, dialog: bool, pressed: &mut Pressed) {
        let params = std::mem::take(&mut self.params);
        // A terminal's answers (`?`, `>`) and SGR mouse reports (`<`) are not keys.
        if matches!(params.first(), Some(b'?' | b'>' | b'<')) {
            return;
        }
        let params = String::from_utf8_lossy(&params).to_string();
        let first = params.split(';').next().unwrap_or("");
        let modified = params.contains(';');
        match (last, first) {
            (b'~', "200") => self.paste = true,
            (b'~', "201") => {
                self.paste = false;
                pressed.key = true;
                self.text(b'~', dialog);
            }
            (b'M', "") => self.parse = Parse::Mouse(3),
            // Up and Down bring back an earlier prompt.
            (b'A' | b'B', _) => {
                pressed.key = true;
                self.text(last, dialog);
            }
            (b'C' | b'D' | b'H' | b'F' | b'Z' | b'~', _) => pressed.key = true,
            // The kitty keyboard protocol: Esc, Enter, Ctrl-C and the rest.
            (b'u', "27") => {
                pressed.key = true;
                pressed.decisive = true;
            }
            (b'u', "13") if !modified => {
                pressed.key = true;
                pressed.decisive = true;
                self.sent(dialog);
            }
            (b'u', "13") => {
                pressed.key = true;
                self.text(b'\n', dialog);
            }
            (b'u', "99") if params.starts_with("99;5") => {
                pressed.key = true;
                pressed.decisive = true;
                self.sent(dialog);
            }
            (b'u', _) => {
                pressed.key = true;
                self.text(b'u', dialog);
            }
            // Focus changes, cursor reports and the rest are the terminal's.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(chunks: &[&[u8]]) -> Keys {
        let mut keys = Keys::default();
        for chunk in chunks {
            keys.feed(chunk, false);
        }
        keys
    }

    #[test]
    fn text_is_a_draft_until_it_is_sent_or_cleared() {
        assert!(typed(&[b"fix the tests"]).draft);
        assert!(!typed(&[b"fix the tests", b"\r"]).draft);
        assert!(!typed(&[b"fix", b"\x03"]).draft);
        assert!(typed(&[b"\r", b"more"]).draft);
        // Deleting it leaves a draft: the run cannot see the box.
        assert!(typed(&[b"x", b"\x7f"]).draft);
    }

    #[test]
    fn a_new_line_in_the_box_is_not_a_send() {
        assert!(typed(&[b"one \\", b"\r"]).draft);
        assert!(typed(&[b"one", b"\x1b\r"]).draft);
        assert!(typed(&[b"one", b"\x1b[13;2u"]).draft);
        assert!(!typed(&[b"one", b"\x1b[13u"]).draft);
    }

    #[test]
    fn a_paste_or_an_earlier_prompt_fills_the_box() {
        assert!(typed(&[b"\x1b[200~line one\nline two\x1b[201~"]).draft);
        assert!(typed(&[b"\x1b[A"]).draft);
        assert!(typed(&[b"\x1bOA"]).draft);
        assert!(typed(&[b"\t"]).draft);
    }

    #[test]
    fn the_terminal_s_own_answers_are_not_keys() {
        let mut keys = Keys::default();
        for answer in [
            &b"\x1b[?62;22c"[..],
            b"\x1b]11;rgb:0000/0000/0000\x1b\\",
            b"\x1b]10;rgb:ffff/ffff/ffff\x07",
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[12;40R",
            b"\x1b[<0;10;5M",
            b"\x1b[?1u",
            b"\x1bP>|kitty\x1b\\",
        ] {
            assert_eq!(keys.feed(answer, false), Pressed::default(), "{answer:?}");
        }
        assert!(!keys.draft);
        // X10 mouse reports carry raw bytes that look like text.
        assert_eq!(keys.feed(b"\x1b[M ab", false), Pressed::default());
        assert!(!keys.draft);
    }

    #[test]
    fn keys_that_answer_a_dialog_are_decisive() {
        let mut keys = Keys::default();
        for decisive in [&b"\r"[..], b"1", b"\x1b", b"\x03", b"\x1b[27u"] {
            let pressed = keys.feed(decisive, true);
            assert!(pressed.key && pressed.decisive, "{decisive:?}");
        }
        for moving in [&b"\x1b[B"[..], b"\x1b[C", b"\x1b[Z"] {
            assert_eq!(
                keys.feed(moving, true),
                Pressed {
                    key: true,
                    decisive: false
                },
                "{moving:?}"
            );
        }
        // Keys that answer a dialog leave the prompt box as it was.
        assert!(!keys.draft);
    }

    #[test]
    fn a_draft_typed_before_a_dialog_stays() {
        let mut keys = Keys::default();
        keys.feed(b"half a thought", false);
        keys.feed(b"1", true);
        keys.feed(b"\r", true);
        assert!(keys.draft);
    }
}
