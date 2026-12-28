//! Where a streamed reply can be cut so that only whole paragraphs show ([`crate::reply_reveal`]'s `paragraph` mode).
//!
//! A blank line ends a paragraph. A list item or an unindented heading starts one. Nothing inside an open code fence
//! counts. A heading or a bold `**Title:**` line waits for the text under it.
//!
//! The boundaries follow T3 Code's `apps/server/src/orchestration-v2/assistantStreaming.ts`
//! (github.com/pingdotgg/t3code), rewritten here.

/// An open code fence: its marker's character and length, its indent, and for a fence opened on a list item's line
/// the column its content must keep (0: none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fence {
    marker: u8,
    len: usize,
    indent: usize,
    min_indent: usize,
}

/// What is known of a message's complete lines. Every position is a byte offset into its text.
#[derive(Debug, Default, Clone)]
pub struct Paragraphs {
    /// How much of the text was read.
    read: usize,
    /// Where the line not yet complete starts.
    line_start: usize,
    fence: Option<Fence>,
    /// The latest point where a paragraph ends, if any.
    boundary: Option<usize>,
    /// The last complete line is a heading or a bold title with nothing under it yet.
    title_waits: bool,
}

impl Paragraphs {
    /// Reads the complete lines of `text` past what was read (`text` extends what was read before).
    pub fn advance(&mut self, text: &str) {
        let mut from = self.read.max(self.line_start);
        while let Some(found) = text[from..].find('\n') {
            let newline = from + found;
            let line = text[self.line_start..newline].trim_end_matches([' ', '\t', '\r']);
            self.line(line, newline);
            self.line_start = newline + 1;
            from = self.line_start;
        }
        self.read = text.len();
    }

    fn line(&mut self, line: &str, newline: usize) {
        let first = self.line_start == 0;
        if let Some(fence) = self.fence
            && fence.min_indent > 0
            && !line.is_empty()
            && indent_of(line).1 < fence.min_indent
        {
            // A fence opened on a list item ends with the item.
            self.fence = None;
        }
        if self.fence.is_none() && !first && !self.title_waits && list_item_start(line) {
            self.boundary = Some(self.line_start);
        }
        if let Some((indent, marker, len, bare)) = fence_of(line) {
            match self.fence {
                None => {
                    self.fence = Some(Fence {
                        marker,
                        len,
                        indent,
                        min_indent: 0,
                    });
                    self.title_waits = false;
                }
                // CommonMark: a closing fence uses the same character, is at least as long, sits at most three
                // columns deeper and carries no info string.
                Some(open) if marker == open.marker && len >= open.len && indent <= open.indent + 3 && bare => {
                    self.fence = None;
                    self.boundary = Some(newline + 1);
                }
                Some(_) => {}
            }
        } else if self.fence.is_none()
            && let Some((marker, len, indent)) = list_item_fence(line)
        {
            self.fence = Some(Fence {
                marker,
                len,
                indent,
                min_indent: indent,
            });
            self.title_waits = false;
        } else if self.fence.is_none() && line.trim_matches([' ', '\t']).is_empty() && !first {
            if !self.title_waits {
                self.boundary = Some(newline + 1);
            }
        } else if self.fence.is_none() {
            if !first && !self.title_waits && top_level_heading(line) {
                self.boundary = Some(self.line_start);
            }
            self.title_waits = section_title(line);
        }
    }

    /// Where the text can be cut now: the last boundary, or the start of a list item being written (the incomplete
    /// line is checked here, as it may still change).
    pub fn ready(&self, text: &str) -> Option<usize> {
        if self.fence.is_none()
            && self.line_start > 0
            && !self.title_waits
            && partial_list_item(&text[self.line_start..])
        {
            return Some(self.line_start);
        }
        self.boundary
    }
}

/// The byte length and the column (tabs stop every four) of the spaces and tabs from `at`, starting at column `col`.
fn skip_indent(line: &str, at: usize, col: usize) -> (usize, usize) {
    let (mut i, mut col) = (at, col);
    for byte in line.as_bytes()[at..].iter() {
        match byte {
            b' ' => col += 1,
            b'\t' => col += 4 - col % 4,
            _ => break,
        }
        i += 1;
    }
    (i, col)
}

fn indent_of(line: &str) -> (usize, usize) {
    skip_indent(line, 0, 0)
}

/// A list marker at the start of `rest` (`-`, `*`, `+`, or one to nine digits and `.` or `)`): its byte length.
fn list_marker(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    match bytes.first()? {
        b'-' | b'*' | b'+' => Some(1),
        b'0'..=b'9' => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            (digits <= 9 && matches!(bytes.get(digits), Some(b'.' | b')'))).then_some(digits + 1)
        }
        _ => None,
    }
}

/// A complete line that starts a list item: a marker then a space or tab.
fn list_item_start(line: &str) -> bool {
    let (at, _) = indent_of(line);
    list_marker(&line[at..]).is_some_and(|len| matches!(line.as_bytes().get(at + len), Some(b' ' | b'\t')))
}

/// An incomplete line that already reads as a list item: a marker, a space, and some text.
fn partial_list_item(rest: &str) -> bool {
    let (at, _) = indent_of(rest);
    let Some(len) = list_marker(&rest[at..]) else {
        return false;
    };
    let after = &rest[at + len..];
    after.starts_with([' ', '\t'])
        && after
            .trim_start_matches([' ', '\t', '\r'])
            .starts_with(|c: char| !matches!(c, ' ' | '\t' | '\r'))
}

/// A code fence line: its indent's column, its marker's character and length, and whether it has nothing after the
/// marker. A backtick fence's info string has no backtick, so "```npm test``` runs" is inline code.
fn fence_of(line: &str) -> Option<(usize, u8, usize, bool)> {
    let (at, col) = indent_of(line);
    let rest = &line[at..];
    let marker = *rest.as_bytes().first()?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|b| *b == marker).count();
    if len < 3 {
        return None;
    }
    let after = &rest[len..];
    if marker == b'`' && after.contains('`') {
        return None;
    }
    Some((col, marker, len, after.is_empty()))
}

/// A fence opened after list markers ("- ```", "1. - ~~~"): its marker and its content's column.
fn list_item_fence(line: &str) -> Option<(u8, usize, usize)> {
    let (mut i, mut col) = indent_of(line);
    let mut matched = false;
    while let Some(len) = list_marker(&line[i..]) {
        let after_marker = col + len;
        (i, col) = skip_indent(line, i + len, after_marker);
        if col == after_marker || col - after_marker > 4 {
            return None;
        }
        matched = true;
    }
    if !matched {
        return None;
    }
    let rest = &line[i..];
    let (_, marker, len, _) = fence_of(rest).filter(|(indent, ..)| *indent == 0)?;
    Some((marker, len, col))
}

/// `#` to `######` then a space, a tab or the line's end, after `at`.
fn heading_at(line: &str, at: usize) -> bool {
    let rest = &line.as_bytes()[at..];
    let hashes = rest.iter().take_while(|b| **b == b'#').count();
    (1..=6).contains(&hashes) && matches!(rest.get(hashes), None | Some(b' ' | b'\t'))
}

/// An unindented heading: it ends the paragraph or list before it without a blank line.
fn top_level_heading(line: &str) -> bool {
    heading_at(line, 0)
}

/// A line that titles what follows: a heading (up to three spaces in), or a line that is all bold, with an optional
/// colon after it ("**Next steps:**", "**Next steps**:").
fn section_title(line: &str) -> bool {
    let spaces = line.bytes().take_while(|b| *b == b' ').count();
    if spaces > 3 {
        return false;
    }
    if heading_at(line, spaces) {
        return true;
    }
    let rest = &line[spaces..];
    let Some(inner) = rest.strip_prefix("**") else {
        return false;
    };
    let bold = |inner: &str| !inner.is_empty() && !inner.contains("**") && !inner.ends_with('*');
    inner.strip_suffix("**").is_some_and(bold) || inner.strip_suffix("**:").is_some_and(bold)
}
