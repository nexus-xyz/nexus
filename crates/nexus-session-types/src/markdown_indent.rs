//! Code composer Tab and Shift+Tab: nest a Markdown list item under the one above, or lift it back.

use std::ops::Range;

use crate::markdown_newline::in_fence;

/// `range` is replaced by `insert`, then `selection` is set. An empty `range` with an empty `insert`
/// means the key was handled and nothing changes, so the caller must not insert a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndentEdit {
    pub range: Range<usize>,
    pub insert: String,
    pub selection: Range<usize>,
}

struct Item {
    indent: usize,
    /// The marker and one space: how far a child item sits to the right of its parent.
    width: usize,
    tabbed: bool,
}

fn list_item(line: &str) -> Option<Item> {
    let indent = line.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
    let rest = &line[indent..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = if digits > 0 && matches!(rest.as_bytes().get(digits), Some(b'.' | b')')) {
        digits + 1
    } else if matches!(rest.as_bytes().first(), Some(b'-' | b'+' | b'*')) {
        1
    } else {
        return None;
    };
    // A marker at the end of the line is an empty item (CommonMark), the moment a person presses Tab after `-`.
    if !matches!(rest.as_bytes().get(marker), None | Some(b' ' | b'\t')) {
        return None;
    }
    Some(Item {
        indent,
        width: marker + 1,
        tabbed: line[..indent].contains('\t'),
    })
}

/// The nearest line above `line_start` that is not blank.
fn line_above(text: &str, line_start: usize) -> Option<&str> {
    let before = text[..line_start].strip_suffix('\n')?;
    before.rsplit('\n').find(|line| !line.trim().is_empty())
}

fn indent_of(line: &str) -> usize {
    line.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count()
}

/// How far the first list line moves: positive to nest it, negative to lift it, and the fill that nests.
fn first_move(text: &str, line_start: usize, item: &Item, outdent: bool) -> (isize, char) {
    if outdent {
        let before = text[..line_start].strip_suffix('\n').unwrap_or("");
        let mut parent = 0;
        for line in before.rsplit('\n').filter(|line| !line.trim().is_empty()) {
            match list_item(line) {
                Some(above) if above.indent < item.indent => {
                    parent = above.indent;
                    break;
                }
                Some(_) => {}
                None => break,
            }
        }
        return (-((item.indent - parent) as isize), ' ');
    }
    // The first Tab brings the line to the depth of the line above. At that depth, each Tab goes one level deeper.
    // One level is the marker width of the item above, or of this item when nothing above is a list item.
    let above = line_above(text, line_start);
    let above_indent = above.map_or(0, indent_of);
    let above_item = above.and_then(list_item);
    let level = above_item.as_ref().unwrap_or(item);
    let (step, fill) = if level.tabbed { (1, '\t') } else { (level.width, ' ') };
    let delta = if item.indent < above_indent {
        above_indent - item.indent
    } else {
        step
    };
    (delta as isize, fill)
}

/// Byte offsets match the desktop app's text selection. Returns `None` when the key keeps its default
/// behaviour: the selection starts in a code fence, or no selected line is a list item (a blank line under a list
/// item counts as one).
pub fn markdown_indent(text: &str, start: usize, end: usize, outdent: bool) -> Option<IndentEdit> {
    if end < start || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return None;
    }
    let first = text[..start].rfind('\n').map_or(0, |at| at + 1);
    if in_fence(&text[..first]) {
        return None;
    }
    let mut last = text[..end].rfind('\n').map_or(0, |at| at + 1);
    // A selection that ends at the start of a line leaves that line out.
    if end > start && last == end && last > first {
        last = text[..end - 1].rfind('\n').map_or(0, |at| at + 1);
    }
    let block_end = text[last..].find('\n').map_or(text.len(), |at| last + at);
    let mut at = first;
    let lines: Vec<(usize, &str)> = text[first..block_end]
        .split('\n')
        .map(|line| {
            let row = (at, line);
            at += line.len() + 1;
            row
        })
        .collect();
    let mut items: Vec<Option<Item>> = lines.iter().map(|(_, line)| list_item(line)).collect();
    // A blank line under a list item, with the caret in it: Tab indents it before the person types the marker.
    if let ([(row, line)], [None]) = (lines.as_slice(), items.as_slice())
        && line.trim().is_empty()
        && let Some(above) = line_above(text, *row).and_then(list_item)
    {
        items[0] = Some(Item {
            indent: indent_of(line),
            width: above.width,
            tabbed: line.contains('\t') || above.tabbed,
        });
    }
    let lead = items.iter().position(Option::is_some)?;
    let lead_item = items[lead].as_ref()?;
    let (shift, fill) = first_move(text, lines[lead].0, lead_item, outdent);

    let mut deltas = Vec::with_capacity(lines.len());
    let mut moved = String::with_capacity(block_end - first + shift.unsigned_abs() * lines.len());
    for (index, ((_, line), item)) in lines.iter().zip(&items).enumerate() {
        if index > 0 {
            moved.push('\n');
        }
        let delta = match item {
            Some(item) if shift < 0 => -(item.indent.min(shift.unsigned_abs()) as isize),
            Some(_) => shift,
            None => 0,
        };
        if delta >= 0 {
            moved.extend(std::iter::repeat_n(fill, delta as usize));
            moved.push_str(line);
        } else {
            moved.push_str(&line[delta.unsigned_abs()..]);
        }
        deltas.push(delta);
    }
    if deltas.iter().all(|delta| *delta == 0) {
        return Some(IndentEdit {
            range: start..start,
            insert: String::new(),
            selection: start..end,
        });
    }

    let map = |pos: usize| -> usize {
        let before_block = lines
            .iter()
            .zip(&deltas)
            .take_while(|((row, line), _)| pos > row + line.len());
        let mut moved_by: isize = before_block.map(|(_, delta)| *delta).sum();
        if let Some(((row, _), delta)) = lines
            .iter()
            .zip(&deltas)
            .find(|((row, line), _)| (*row..=row + line.len()).contains(&pos))
        {
            // A selection that starts a line keeps the indent it gains. A caret moves with its text.
            let own = if *delta > 0 && pos == *row && start != end {
                0
            } else {
                (*delta).max(-((pos - row) as isize))
            };
            moved_by += own;
        }
        (pos as isize + moved_by) as usize
    };
    Some(IndentEdit {
        range: first..block_end,
        insert: moved,
        selection: map(start)..map(end),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the key with the caret at `|`, or the selection between `«` and `»`, and prints the
    /// result the same way. (`[` and `]` would clash with task boxes.)
    fn press(before: &str, outdent: bool) -> Option<String> {
        let (text, start, end) = if let (Some(open), Some(close)) = (before.find('«'), before.find('»')) {
            let text = before.replace(['«', '»'], "");
            (text, open, close - '«'.len_utf8())
        } else {
            let at = before.find('|').expect("a caret");
            (before.replace('|', ""), at, at)
        };
        let edit = markdown_indent(&text, start, end, outdent)?;
        let mut out = text;
        out.replace_range(edit.range.clone(), &edit.insert);
        if edit.selection.is_empty() {
            out.insert(edit.selection.start, '|');
        } else {
            out.insert(edit.selection.end, '»');
            out.insert(edit.selection.start, '«');
        }
        Some(out)
    }
    fn tab(before: &str) -> Option<String> {
        press(before, false)
    }
    fn shift_tab(before: &str) -> Option<String> {
        press(before, true)
    }

    #[test]
    fn tab_nests_an_item_under_the_item_above_and_keeps_the_caret() {
        for (before, after) in [
            ("- first\n- second|", "- first\n  - second|"),
            ("- first\n- sec|ond", "- first\n  - sec|ond"),
            ("1. first\n2. second|", "1. first\n   2. second|"),
            ("10. first\n11. second|", "10. first\n    11. second|"),
            ("+ a\n+ b|", "+ a\n  + b|"),
            ("* a\n* b|", "* a\n  * b|"),
            ("- [ ] a\n- [x] b|", "- [ ] a\n  - [x] b|"),
            ("- a\n  - b\n  - c|", "- a\n  - b\n    - c|"),
            ("\t- a\n\t- b|", "\t- a\n\t\t- b|"),
            ("- café\n- é|", "- café\n  - é|"),
        ] {
            assert_eq!(tab(before).as_deref(), Some(after), "{before:?}");
        }
    }

    #[test]
    fn a_bare_marker_is_an_empty_item_that_nests_and_lifts() {
        for (before, after) in [
            ("-\n-|", "-\n  -|"),
            ("- a\n-|", "- a\n  -|"),
            ("1.\n2.|", "1.\n   2.|"),
            ("-\n|-", "-\n  |-"),
        ] {
            assert_eq!(tab(before).as_deref(), Some(after), "{before:?}");
        }
        assert_eq!(shift_tab("-\n  -|").as_deref(), Some("-\n-|"));
        for text in ["---|", "--|", "-x|", "1.5|"] {
            assert!(tab(text).is_none(), "{text:?}");
        }
    }

    #[test]
    fn the_first_tab_reaches_the_line_above_and_each_further_tab_goes_one_level_deeper() {
        for (before, after) in [
            ("    - a\n- b|", "    - a\n    - b|"),
            ("    - a\n  - b|", "    - a\n    - b|"),
            ("- a\n  - b|", "- a\n    - b|"),
            ("1. a\n   2. b|", "1. a\n      2. b|"),
        ] {
            assert_eq!(tab(before).as_deref(), Some(after), "{before:?}");
        }
    }

    #[test]
    fn tab_on_a_blank_line_under_a_list_item_indents_before_the_marker_is_typed() {
        for (before, after) in [
            ("- a\n    - b\n|", "- a\n    - b\n    |"),
            ("- a\n    - b\n    |", "- a\n    - b\n      |"),
            ("    - b\n  |", "    - b\n    |"),
            ("- a\n|", "- a\n  |"),
            ("- a\n\n|", "- a\n\n  |"),
            ("\t\t- b\n|", "\t\t- b\n\t\t|"),
        ] {
            assert_eq!(tab(before).as_deref(), Some(after), "{before:?}");
        }
        for before in ["|", "text\n|", "- a\nhello|", "- a\n|hello"] {
            assert!(tab(before).is_none(), "{before:?}");
        }
    }

    #[test]
    fn the_first_item_and_an_item_after_text_nest_by_their_own_marker() {
        for (before, after) in [
            ("- only|", "  - only|"),
            ("-|", "  -|"),
            ("1. only|", "   1. only|"),
            ("text\n- item|", "text\n  - item|"),
            ("- a\n\n- b|", "- a\n\n  - b|"),
            ("\t- tabbed|", "\t\t- tabbed|"),
        ] {
            assert_eq!(tab(before).as_deref(), Some(after), "{before:?}");
        }
    }

    #[test]
    fn shift_tab_lifts_an_item_to_its_parents_level() {
        for (before, after) in [
            ("- first\n  - second|", "- first\n- second|"),
            ("- a\n  - b\n    - c|", "- a\n  - b\n  - c|"),
            ("1. first\n   2. second|", "1. first\n2. second|"),
            ("\t- a\n\t\t- b|", "\t- a\n\t- b|"),
            ("  - orphan|", "- orphan|"),
            ("- a\n  - b|ee", "- a\n- b|ee"),
        ] {
            assert_eq!(shift_tab(before).as_deref(), Some(after), "{before:?}");
        }
    }

    #[test]
    fn shift_tab_at_the_left_edge_is_handled_and_changes_nothing() {
        let edit = markdown_indent("- a", 3, 3, true).expect("handled");
        assert!(edit.range.is_empty() && edit.insert.is_empty());
    }

    #[test]
    fn a_selection_moves_every_list_line_by_the_first_lines_amount() {
        assert_eq!(tab("- a\n«- b\n- c»").as_deref(), Some("- a\n«  - b\n  - c»"));
        assert_eq!(shift_tab("- a\n  «- b\n  - c»").as_deref(), Some("- a\n«- b\n- c»"));
        assert_eq!(
            tab("- a\n«- b\ntext\n- c»").as_deref(),
            Some("- a\n«  - b\ntext\n  - c»")
        );
    }

    #[test]
    fn a_selection_ending_at_a_line_start_leaves_that_line_out() {
        let text = "- a\n- b\n- c";
        let edit = markdown_indent(text, 4, 8, false).expect("edit");
        let mut out = text.to_string();
        out.replace_range(edit.range, &edit.insert);
        assert_eq!(out, "- a\n  - b\n- c");
        assert_eq!(edit.selection, 4..10);
    }

    #[test]
    fn ordinary_lines_and_code_fences_keep_the_default_key() {
        for before in [
            "plain text|",
            "1.not a list\n1.nope|",
            "```text\n- a\n- b|",
            "~~~\n- a\n- b|",
            "-not a list|",
        ] {
            assert!(tab(before).is_none(), "{before:?}");
            assert!(shift_tab(before).is_none(), "{before:?}");
        }
        assert_eq!(
            tab("```\ncode\n```\n- a\n- b|").as_deref(),
            Some("```\ncode\n```\n- a\n  - b|")
        );
    }

    #[test]
    fn invalid_offsets_leave_the_input_alone() {
        assert!(markdown_indent("- é\n- é", 3, 3, false).is_none());
        assert!(markdown_indent("- a", 3, 1, false).is_none());
    }
}
