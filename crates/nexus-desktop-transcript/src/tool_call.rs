//! A tool call's row on the session page: it opens to what it did, as the Nexus app's does (`ToolBody` and
//! `OutputPreview` in Nexus UI's `work-run.tsx`): the file it acts on, then its command, its edit as lines taken out
//! and put in, the file it wrote, the plan's steps or its input, then its output cut to four lines with "Show all N
//! lines". Desktop's session page and the browser app draw it; what a click does is theirs ([`Clicks`]).

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::disclosure;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::tool_rows;

use crate::diff_fold::{self, FoldAction};
use crate::read::ToolCall;
use crate::tool_input::{ADDED, diff_lines, pre_marked, quiet, text, tool_input_with};
use crate::tool_rows::{tool_mark, tool_row};

/// What a call's row shows.
pub struct CallRow<'a> {
    pub ix: usize,
    pub name: &'a str,
    pub summary: &'a str,
    pub call: &'a ToolCall,
    /// The agent still waits for it.
    pub running: bool,
    pub open: bool,
    /// The pointer is on it: its chevron shows.
    pub hovered: bool,
    /// Its whole output shows.
    pub all: bool,
    /// The folded diffs the person opened, by [`diff_fold::fold_key`].
    pub shown_diffs: &'a HashSet<String>,
    /// Find's matches in its output.
    pub marks: Vec<(Range<usize>, HighlightStyle)>,
    /// What goes between the row and its body: "Move to background", or why a click failed.
    pub under: Vec<AnyElement>,
}

type OnClick = dyn Fn(&ClickEvent, &mut Window, &mut App);
type OnHover = dyn Fn(&bool, &mut Window, &mut App);
type OnDiff = dyn Fn(&str, FoldAction, &mut Window, &mut App);
type OnPath = dyn Fn(&str, &mut Window, &mut App);

/// What the row's clicks do.
pub struct Clicks {
    pub hover: Box<OnHover>,
    pub row: Box<OnClick>,
    pub show_all: Box<OnClick>,
    /// "Show diff" and "Hide diff", with the diff's key.
    pub diff: Rc<OnDiff>,
    /// "Open in Changes", with the file's path. None where there is no Changes tool: then it does not show.
    pub changes: Option<Rc<OnPath>>,
}

/// The lines an edit takes out and puts in, as the row's "+3 −1" says them; None for calls that edit nothing.
fn edit_counts(name: &str, call: &ToolCall) -> Option<(usize, usize)> {
    let (before, after) = match name {
        "Edit" => (text(&call.input, "old_string"), text(&call.input, "new_string")),
        "Write" => ("", text(&call.input, "content")),
        _ => return None,
    };
    let (added, removed) = diff_fold::changed_lines(&tool_rows::diff_rows(before, after));
    (added + removed > 0).then_some((added, removed))
}

/// The text a call's output draws: the whole output, or its first and last lines around a line saying how many are
/// left out, with `marks` (ranges of `text`) moved to where they draw. Marks in the lines left out are dropped.
pub fn drawn_output<T>(text: &str, all: bool, marks: Vec<(Range<usize>, T)>) -> (String, Vec<(Range<usize>, T)>) {
    let trimmed = text.trim_end_matches('\n');
    let preview = tool_rows::preview_output(text);
    if all || preview.more == 0 {
        let marks = marks
            .into_iter()
            .filter(|(range, _)| range.end <= trimmed.len())
            .collect();
        return (trimmed.to_string(), marks);
    }
    let label = tool_rows::more_lines_label(preview.more);
    let shown = format!("{}\n{}\n{}", preview.head, label, preview.tail);
    let tail_from = trimmed.len() - preview.tail.len();
    let tail_to = preview.head.len() + 1 + label.len() + 1;
    let marks = marks
        .into_iter()
        .filter_map(|(range, style)| {
            if range.end <= preview.head.len() {
                Some((range, style))
            } else if range.start >= tail_from && range.end <= trimmed.len() {
                Some((
                    range.start - tail_from + tail_to..range.end - tail_from + tail_to,
                    style,
                ))
            } else {
                None
            }
        })
        .collect();
    (shown, marks)
}

/// A call's row (not a failed one), and its body once open.
pub fn call_row(mut row: CallRow<'_>, clicks: Clicks, palette: Palette) -> AnyElement {
    let CallRow { ix, call, open, .. } = row;
    let (marks, under) = (std::mem::take(&mut row.marks), std::mem::take(&mut row.under));
    let Clicks {
        hover,
        row: click,
        show_all,
        diff,
        changes,
    } = clicks;
    let head = tool_row(
        ("tool", ix),
        tool_mark(row.name, palette),
        row.name,
        row.summary,
        row.running,
        palette,
    )
    .debug_selector(move || format!("tool-row-{ix}"))
    .cursor_pointer()
    .when_some(edit_counts(row.name, call), |line, (added, removed)| {
        line.child(
            h_flex()
                .flex_none()
                .gap(px(4.))
                .text_size(px(13.))
                .when(added > 0, |counts| {
                    counts.child(div().text_color(gpui_kit::rgb(ADDED)).child(format!("+{added}")))
                })
                .when(removed > 0, |counts| {
                    counts.child(
                        div()
                            .text_color(palette.destructive)
                            .child(format!("\u{2212}{removed}")),
                    )
                }),
        )
    })
    // The row opens to what it did: the chevron fades in under the pointer over `HOVER`, as the fill does, and
    // stays while open.
    .child(motion::fade_to(
        div().flex_none().child(disclosure("disclosure", open, palette.faint)),
        "chevron",
        if open || row.hovered { 1. } else { 0. },
    ))
    .on_hover(hover)
    .on_click(click);
    let id = SharedString::from(format!("tool-body-{}", call.id));
    // Each part under the row brings its own 4px above it, so a closed body takes no room.
    let body = open.then(|| {
        div()
            .pt(px(4.))
            .child(
                v_flex()
                    .w_full()
                    .pl(px(28.))
                    .gap(px(6.))
                    .child(input(&row, &diff, changes.as_ref(), palette))
                    .child(output(ix, call, row.all, marks, show_all, palette)),
            )
            .into_any_element()
    });
    v_flex()
        .w_full()
        .child(head)
        .children(under)
        // The body unfolds and folds over `COLLAPSE`, as the chevron turns (`motion/reveal.rs`).
        .child(motion::reveal(id, open, body))
        .into_any_element()
}

/// A diff above the limit folds ([`diff_fold`]); "Show diff" and "Hide diff" keep their state per diff.
fn input(row: &CallRow<'_>, diff: &Rc<OnDiff>, changes: Option<&Rc<OnPath>>, palette: Palette) -> AnyElement {
    let path = text(&row.call.input, "file_path");
    tool_input_with(row.name, row.call, palette, &mut |index, rows| {
        let counts = diff_fold::changed_lines(&rows);
        if !diff_fold::foldable(counts.0, counts.1) {
            return diff_lines(rows, palette);
        }
        let key = diff_fold::fold_key(&row.call.id, index);
        let open = row.shown_diffs.contains(&key);
        v_flex()
            .w_full()
            .gap(px(4.))
            .child(fold_header(&key, path, counts, open, diff.clone(), changes, palette))
            .when(open, |column| column.child(diff_lines(rows, palette)))
            .into_any_element()
    })
}

fn output(
    ix: usize,
    call: &ToolCall,
    all: bool,
    marks: Vec<(Range<usize>, HighlightStyle)>,
    show_all: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    palette: Palette,
) -> AnyElement {
    let Some(output) = &call.output else {
        return quiet("No result yet.", palette);
    };
    if output.text.trim().is_empty() {
        return div().into_any_element();
    }
    let preview = tool_rows::preview_output(&output.text);
    let (shown, marks) = drawn_output(&output.text, all, marks);
    v_flex()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(11.))
                .text_color(palette.faint)
                .child(if output.error { "Error" } else { "Output" }),
        )
        .child(pre_marked(shown, marks, palette).when(output.error, |box_| box_.text_color(palette.destructive)))
        .when(!all && preview.more > 0, |column| {
            column.child(
                div()
                    .id(("show-all", ix))
                    .debug_selector(move || format!("show-all-{ix}"))
                    .text_size(px(12.5))
                    .text_color(palette.muted)
                    .cursor_pointer()
                    .hover(|style| style.text_color(palette.foreground))
                    .child(tool_rows::show_all_label(preview.total))
                    .on_click(show_all),
            )
        })
        .when(output.truncated, |column| {
            column.child(quiet("Cut at 64 KiB.", palette))
        })
        .into_any_element()
}

/// A folded diff's row: its file, "+N −M lines", "Show diff" (or "Hide diff" once open) and "Open in Changes", which
/// shows the file in the Changes tool as following the agent's edits does, and leaves the fold as it is.
fn fold_header(
    key: &str,
    path: &str,
    (added, removed): (usize, usize),
    open: bool,
    diff: Rc<OnDiff>,
    changes: Option<&Rc<OnPath>>,
    palette: Palette,
) -> AnyElement {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let button = |id: String, label: &'static str| {
        h_flex()
            .id(SharedString::from(id))
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .rounded(px(6.))
            .bg(palette.hover)
            .text_size(px(12.))
            .text_color(palette.muted)
            .cursor_pointer()
            .hover(|style| style.text_color(palette.foreground))
            .child(label)
    };
    let (label, action) = if open {
        ("Hide diff", FoldAction::HideDiff)
    } else {
        ("Show diff", FoldAction::ShowDiff)
    };
    let toggle = {
        let key = key.to_string();
        button(format!("diff-fold-{key}"), label).on_click(move |_, window, cx| diff(&key, action, window, cx))
    };
    let changes = changes.filter(|_| !path.is_empty()).map(|changes| {
        let (changes, path) = (changes.clone(), path.to_string());
        button(format!("diff-changes-{key}"), "Open in Changes")
            .on_click(move |_, window, cx| changes(&path, window, cx))
    });
    h_flex()
        .w_full()
        .px(px(12.))
        .py(px(6.))
        .gap(px(8.))
        .rounded(px(nexus_desktop_ui::tokens::radius::CONTROL))
        .bg(palette.raised)
        .text_size(px(12.5))
        .child(
            div()
                .min_w(px(0.))
                .text_color(palette.foreground)
                .font_family("Geist Mono")
                .child(name),
        )
        .child(
            h_flex()
                .flex_none()
                .gap(px(4.))
                .child(div().text_color(gpui_kit::rgb(ADDED)).child(format!("+{added}")))
                .child(
                    div()
                        .text_color(palette.destructive)
                        .child(format!("\u{2212}{removed}")),
                )
                .child(
                    div()
                        .text_color(palette.faint)
                        .child(if open { "lines" } else { "lines, folded" }),
                ),
        )
        .child(div().flex_1())
        .child(toggle)
        .children(changes)
        .into_any_element()
}

#[cfg(test)]
#[path = "tool_call_tests.rs"]
mod tests;
