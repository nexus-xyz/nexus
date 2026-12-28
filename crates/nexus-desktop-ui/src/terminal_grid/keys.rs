//! What the keys, a paste and the wheel send to the program in a terminal, as xterm sends it.

use alacritty_terminal::term::TermMode;
use gpui_kit::Keystroke;

/// What a key sends to the shell, as xterm sends it. None: not the terminal's key (an app shortcut).
pub fn key_bytes(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let modifiers = &keystroke.modifiers;
    if modifiers.platform || modifiers.function && keystroke.key.len() == 1 {
        return None;
    }
    // xterm's modifier parameter: 1, plus 1 for Shift, 2 for Alt, 4 for Ctrl.
    let parameter = 1 + u8::from(modifiers.shift) + 2 * u8::from(modifiers.alt) + 4 * u8::from(modifiers.control);
    let cursor = |end: char| -> Vec<u8> {
        if parameter > 1 {
            format!("\x1b[1;{parameter}{end}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{end}").into_bytes()
        } else {
            format!("\x1b[{end}").into_bytes()
        }
    };
    let tilde = |code: u8| -> Vec<u8> {
        if parameter > 1 {
            format!("\x1b[{code};{parameter}~").into_bytes()
        } else {
            format!("\x1b[{code}~").into_bytes()
        }
    };
    let alt = |bytes: Vec<u8>| -> Vec<u8> {
        if modifiers.alt {
            [vec![0x1b], bytes].concat()
        } else {
            bytes
        }
    };
    let bytes = match keystroke.key.as_str() {
        "enter" => alt(b"\r".to_vec()),
        "backspace" if modifiers.control => alt(vec![0x08]),
        "backspace" => alt(vec![0x7f]),
        "tab" if modifiers.shift => b"\x1b[Z".to_vec(),
        "tab" => alt(b"\t".to_vec()),
        "escape" => alt(vec![0x1b]),
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => b"\x1bOP".to_vec(),
        "f2" => b"\x1bOQ".to_vec(),
        "f3" => b"\x1bOR".to_vec(),
        "f4" => b"\x1bOS".to_vec(),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        "space" if modifiers.control => vec![0],
        key if modifiers.control => {
            let mut chars = key.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return None;
            };
            let code = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                '@' | '2' => 0,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '^' | '6' => 0x1e,
                '_' | '-' | '/' | '7' => 0x1f,
                '8' | '?' => 0x7f,
                _ => return None,
            };
            alt(vec![code])
        }
        _ => {
            let text = keystroke
                .key_char
                .clone()
                .or_else(|| (keystroke.key == "space").then(|| " ".to_string()))?;
            alt(text.into_bytes())
        }
    };
    Some(bytes)
}

/// The bytes of a paste. A program that asked for bracketed paste gets it marked, so a pasted line does not run.
pub fn pasted(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    let bytes = if bracketed {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
    } else {
        text
    };
    bytes.into_bytes()
}

/// What a wheel turn of whole lines does.
#[derive(Debug, PartialEq)]
pub enum Wheel {
    /// Bytes for the program: mouse wheel reports, or arrow keys.
    Send(Vec<u8>),
    /// Move the view through the scrollback; positive goes up.
    Scroll(i32),
}

/// The wheel as xterm and Alacritty treat it. `lines` > 0 is up; `cell` is the 1-based (column, row) under the pointer.
/// - A program that asked for mouse reports (Claude Code, htop, vim with `mouse=a`) gets wheel reports.
/// - A full-screen program without them (less, man) gets arrow keys, while it keeps alternate scroll on.
/// - Otherwise, and always with Shift held, the view scrolls through the scrollback.
pub fn wheel_action(mode: TermMode, lines: i32, shift: bool, (column, row): (usize, usize)) -> Wheel {
    let count = lines.unsigned_abs() as usize;
    if !shift && mode.intersects(TermMode::MOUSE_MODE) {
        // Buttons 64 and 65: wheel up and down.
        let button = if lines > 0 { 64 } else { 65 };
        let report = if mode.contains(TermMode::SGR_MOUSE) {
            format!("\x1b[<{button};{column};{row}M").into_bytes()
        } else {
            // The legacy encoding adds 32 to each value in a byte, so it stops at column and row 223.
            let byte = |value: usize| (32 + value.min(223)) as u8;
            vec![0x1b, b'[', b'M', 32 + button, byte(column), byte(row)]
        };
        return Wheel::Send(report.repeat(count));
    }
    if !shift && mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        let key = match (lines > 0, mode.contains(TermMode::APP_CURSOR)) {
            (true, true) => "\x1bOA",
            (true, false) => "\x1b[A",
            (false, true) => "\x1bOB",
            (false, false) => "\x1b[B",
        };
        return Wheel::Send(key.repeat(count).into_bytes());
    }
    Wheel::Scroll(lines)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn stroke(text: &'static str) -> Keystroke {
        Keystroke::parse(text).unwrap_or_else(|_| panic!("{text} is a keystroke"))
    }

    #[test]
    fn keys_send_what_xterm_sends() {
        assert_eq!(key_bytes(&stroke("enter"), false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes(&stroke("backspace"), false), Some(vec![0x7f]));
        assert_eq!(key_bytes(&stroke("ctrl-c"), false), Some(vec![3]));
        assert_eq!(key_bytes(&stroke("up"), false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes(&stroke("up"), true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes(&stroke("ctrl-left"), false), Some(b"\x1b[1;5D".to_vec()));
        assert_eq!(key_bytes(&stroke("shift-tab"), false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(key_bytes(&stroke("cmd-k"), false), None);
    }

    #[test]
    fn the_wheel_scrolls_the_scrollback_unless_a_program_takes_it() {
        let shell = TermMode::default();
        assert_eq!(wheel_action(shell, 3, false, (1, 1)), Wheel::Scroll(3));
        assert_eq!(wheel_action(shell, -2, false, (1, 1)), Wheel::Scroll(-2));
        // A full-screen program with no mouse reports (less) gets arrows, in its cursor mode.
        let less = shell | TermMode::ALT_SCREEN;
        assert_eq!(
            wheel_action(less, 2, false, (1, 1)),
            Wheel::Send(b"\x1b[A\x1b[A".to_vec())
        );
        assert_eq!(
            wheel_action(less | TermMode::APP_CURSOR, -1, false, (1, 1)),
            Wheel::Send(b"\x1bOB".to_vec())
        );
        // Alternate scroll turned off: the wheel does not type.
        assert_eq!(
            wheel_action(less - TermMode::ALTERNATE_SCROLL, 1, false, (1, 1)),
            Wheel::Scroll(1)
        );
        // A program that asked for mouse reports (Claude Code, htop) gets wheel reports, not arrows.
        let tui = less | TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        assert_eq!(
            wheel_action(tui, 1, false, (5, 7)),
            Wheel::Send(b"\x1b[<64;5;7M".to_vec())
        );
        assert_eq!(
            wheel_action(tui, -2, false, (5, 7)),
            Wheel::Send(b"\x1b[<65;5;7M\x1b[<65;5;7M".to_vec())
        );
        assert_eq!(
            wheel_action(less | TermMode::MOUSE_DRAG, -1, false, (5, 300)),
            Wheel::Send(vec![0x1b, b'[', b'M', 32 + 65, 32 + 5, 32 + 223])
        );
        // Shift always scrolls the scrollback, as in xterm and Alacritty.
        assert_eq!(wheel_action(tui, 1, true, (5, 7)), Wheel::Scroll(1));
    }
}
