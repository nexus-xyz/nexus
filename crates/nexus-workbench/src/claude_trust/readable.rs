//! What the person reads before they allow something: a command must not look shorter than it is, or like another one.

/// Characters that a screen does not show, that look like a space, or that turn the order of a text.
fn hides(c: char) -> bool {
    match c {
        '\n' | '\t' => false,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{2800}'
        | '\u{3164}' | '\u{feff}' | '\u{ffa0}' => true,
        '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{fff0}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e0fff}' => true,
        c => c.is_control() || (c.is_whitespace() && c != ' '),
    }
}

/// A longer row of spaces and line ends than this pushes what comes after it out of sight.
const BLANK: usize = 24;

/// More of a text than this is no command to read in a question. Its start and its end stay.
const START: usize = 1300;
const END: usize = 700;

/// `text` as the person can judge it: what is hidden in it is written out, and it says where something is left out.
pub(crate) fn readable(text: &str) -> String {
    let mut shown = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if hides(c) {
            shown.extend(c.escape_unicode());
            continue;
        }
        let blank = |c: &char| [' ', '\t', '\n'].contains(c);
        if !blank(&c) {
            shown.push(c);
            continue;
        }
        let mut row = String::from(c);
        while let Some(next) = rest.next_if(blank) {
            row.push(next);
        }
        match row.len() > BLANK {
            true => shown.push_str(&format!(" [{} blank characters] ", row.len())),
            false => shown.push_str(&row),
        }
    }
    let count = shown.chars().count();
    if count <= START + END {
        return shown;
    }
    let start: String = shown.chars().take(START).collect();
    let end: String = shown.chars().skip(count - END).collect();
    let left = count - START - END;
    format!("{start}\n[{left} characters are left out here. Read the file before you allow it.]\n{end}")
}

/// `text` on one line of a Markdown message, as code that nothing in the text can end.
pub(crate) fn in_a_line(text: &str) -> String {
    let text = text.replace('\n', " ⏎ ");
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or_default();
    let fence = "`".repeat(longest + 1);
    let gap = if longest > 0 { " " } else { "" };
    format!("{fence}{gap}{text}{gap}{fence}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_command_says_that_it_is_cut_and_shows_its_end() {
        let shown = readable(&format!("{}; last | sh", "true ".repeat(1000)));
        assert!(shown.contains("characters are left out here"), "{shown}");
        assert!(shown.ends_with("; last | sh"), "{shown}");
    }

    #[test]
    fn a_row_of_blanks_is_counted() {
        let shown = readable(&format!("echo ok{}; last", " ".repeat(3000)));
        assert_eq!(shown, "echo ok [3000 blank characters] ; last");
        assert_eq!(readable("one\n    two é"), "one\n    two é");
    }

    #[test]
    fn hidden_characters_are_written_out() {
        assert_eq!(
            readable("echo \u{202e}abc\u{200b}\r\u{a0}\u{e0041}"),
            "echo \\u{202e}abc\\u{200b}\\u{d}\\u{a0}\\u{e0041}"
        );
    }

    #[test]
    fn a_line_of_code_keeps_its_own_backticks() {
        assert_eq!(in_a_line("./x.sh"), "`./x.sh`");
        assert_eq!(in_a_line("a `b`\nc"), "`` a `b` ⏎ c ``");
    }
}
