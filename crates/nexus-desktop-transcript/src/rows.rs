//! Transcript rows that hold no state: a sub-agent's row and its end, a failed tool call and a session that could not
//! start. They take their clicks as closures. Desktop's session page and the browser app draw them.

use std::ops::Range;

use crate::read::AgentEnd;
use crate::subagent_rows::{AgentRow, Mark};
use crate::tool_rows::{ASK_TO_FIX, tool_row};
use crate::transcript_lines::output_box;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::{disclosure, glyph};
use nexus_desktop_ui::dock_pieces::action_button;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::status_marks::SPINNER_TURN;
use nexus_session_types::crew_fold::AgentStatus;

/// A click a row hands back to the window.
pub trait Click: Fn(&ClickEvent, &mut Window, &mut App) + 'static {}
impl<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static> Click for F {}

/// A mark of the canon's: a turning arc for running, a filled dot for needs you, an open circle for queued, a check
/// for done, a square for stopped, a red cross for failed. Only the cross wears a colour of its own.
pub fn mark_view(mark: Mark, palette: Palette) -> AnyElement {
    let ring = |color: Hsla| div().size(px(10.)).rounded_full().border(px(1.5)).border_color(color);
    let frame = div().size(px(16.)).flex_none().flex().items_center().justify_center();
    match mark {
        // It turns as the sidebar's running mark does, on the app-wide clock, so every running row turns together.
        Mark::Running => glyph(Lucide::LoaderCircle, palette.text_2())
            .with_animation(
                "agent-running-mark",
                Animation::new(SPINNER_TURN)
                    .repeat_synced()
                    .with_max_fps(nexus_desktop_ui::motion::LOOP_FPS),
                |icon, delta| icon.transform(Transformation::rotate(percentage(delta))),
            )
            .into_any_element(),
        Mark::Needs => frame
            .child(div().size(px(8.)).rounded_full().bg(palette.status_waiting))
            .into_any_element(),
        Mark::Idle => frame.child(ring(palette.text_2())).into_any_element(),
        Mark::Done => glyph(Lucide::Check, palette.text_2()).into_any_element(),
        Mark::Stopped => frame
            .child(
                div()
                    .size(px(9.))
                    .rounded(px(2.))
                    .border(px(1.5))
                    .border_color(palette.text_2()),
            )
            .into_any_element(),
        Mark::Failed => glyph(Lucide::X, palette.status_failed).into_any_element(),
    }
}

/// A sub-agent's row (`tool-view.tsx`'s `AgentRow`): how it stands, what it does, its type or what it does now,
/// and its steps. `mark` is its state's shape. `inspect` is Open's click; without it Open does not show. `toggle` opens it to what it did, or folds
/// it to this one line. It has no tooltip: a prompt covers the screen, and Open shows it.
pub fn agent_row(
    row: &AgentRow,
    open: bool,
    mark: AnyElement,
    palette: Palette,
    inspect: Option<impl Click>,
    toggle: impl Click,
) -> Stateful<Div> {
    let title = row
        .title
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Sub-agent")
        .to_string();
    let row_id: SharedString = format!("agent-{}", row.call_id).into();
    let inspect_id: SharedString = format!("inspect-agent-{}", row.call_id).into();
    let title_id: SharedString = format!("agent-title-{}", row.call_id).into();
    let word = |color: Hsla, text: SharedString| div().flex_none().whitespace_nowrap().text_color(color).child(text);
    let selector = row_id.to_string();
    h_flex()
        .id(row_id)
        .debug_selector(move || selector)
        .w_full()
        .min_h(px(28.))
        .px(px(8.))
        .mx(px(-8.))
        .gap(px(8.))
        .rounded(px(8.))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .child(if row.policy.is_some() {
            glyph(Lucide::ShieldOff, palette.faint).into_any_element()
        } else {
            mark
        })
        .when(row.policy.is_some(), |line| {
            line.child(word(palette.faint, "Blocked".into()))
        })
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_color(palette.foreground)
                .child(nexus_desktop_ui::tooltip::truncated(title_id, title)),
        )
        .when(row.status == AgentStatus::Needs, |line| {
            line.child(word(palette.foreground, row.state_word().into()))
        })
        .when(row.status == AgentStatus::Stopped, |line| {
            line.child(word(palette.faint, row.state_word().into()))
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_color(palette.faint)
                .child(row.aside().unwrap_or_default().to_string()),
        )
        .when_some(row.meta(), |line, meta| line.child(word(palette.faint, meta.into())))
        .when(row.status == AgentStatus::Failed && row.policy.is_none(), |line| {
            line.child(word(palette.status_failed, row.state_word().into()))
        })
        .when_some(inspect, |line, inspect| {
            line.child(
                div()
                    .id(inspect_id)
                    .flex_none()
                    .whitespace_nowrap()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(8.))
                    .text_color(palette.muted)
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.selected))
                    .child("Open")
                    .on_click(inspect),
            )
        })
        .child(disclosure("disclosure", open, palette.faint))
        .on_click(toggle)
}

/// The word on the row of a cloud start that was refused; opening the row shows why.
pub const COULDNT_START: &str = "Couldn't start";

/// What a failed tool call shows. `marks` are Find's matches in `error`.
pub struct FailedTool<'a> {
    pub ix: usize,
    pub call_id: &'a str,
    pub name: &'a str,
    pub summary: &'a str,
    pub error: &'a str,
    pub open: bool,
    pub marks: Vec<(Range<usize>, HighlightStyle)>,
    /// A refused cloud start: "Couldn't start" in the failed tone in place of "Failed" (board W2 of the cloud
    /// subsessions design page).
    pub couldnt_start: bool,
}

/// A tool call that failed: a red ✕ in place of its icon, its words as any call's, and "Failed" after them in the
/// row's tone (red is only the ✕, TR-W8). A click (`toggle`) opens the error under the row (`tool-row.tsx` expands a
/// call to its output), with the canon's ways on: Ask the agent to fix it (`fix`, when shown), and Copy error (TR-M4).
pub fn failed_tool(tool: FailedTool<'_>, palette: Palette, toggle: impl Click, fix: Option<impl Click>) -> AnyElement {
    let FailedTool {
        ix,
        call_id,
        name,
        summary,
        error,
        open,
        marks,
        couldnt_start,
    } = tool;
    let (word, tone) = if couldnt_start {
        (COULDNT_START, palette.destructive)
    } else {
        ("Failed", palette.muted)
    };
    let row = tool_row(
        ("tool", ix),
        glyph(Lucide::CircleX, palette.status_failed),
        name,
        summary,
        false,
        palette,
    )
    .child(div().flex_none().text_size(px(13.)).text_color(tone).child(word));
    let area = SharedString::from(format!("tool-error-{call_id}"));
    // With no error text there is nothing to open: no chevron, no pointer.
    let row = if error.is_empty() {
        row.into_any_element()
    } else {
        row.cursor_pointer()
            .child(disclosure("disclosure", open, palette.faint))
            .on_click(toggle)
            .into_any_element()
    };
    let shown = open && !error.is_empty();
    let body = shown.then(|| {
        let copy = error.to_string();
        v_flex()
            .w_full()
            .pt(px(4.))
            .gap(px(4.))
            .child(output_box(palette).child(StyledText::new(error.to_string()).with_highlights(marks)))
            .child(
                h_flex()
                    .gap(px(6.))
                    .when_some(fix, |row, fix| {
                        row.child(
                            action_button(("fix-step", ix), None, ASK_TO_FIX, false, palette)
                                .border_1()
                                .border_color(palette.border)
                                .on_click(fix),
                        )
                    })
                    .child(
                        action_button(("copy-error", ix), None, "Copy error", false, palette)
                            .on_click(move |_, _, cx| nexus_desktop_ui::clipboard::write(copy.clone(), cx)),
                    ),
            )
            .into_any_element()
    });
    // The error unfolds and folds over `COLLAPSE`, as the chevron turns (`motion/reveal.rs`).
    v_flex()
        .w_full()
        .child(row)
        .child(nexus_desktop_ui::motion::reveal(area, shown, body))
        .into_any_element()
}

/// The end of a sub-agent's open body (`AgentBody`): "Starting…" or "No steps recorded." when nothing went under it,
/// the text it is still writing, and its result once it stopped running.
pub fn render_agent_end(end: &AgentEnd, draft: Option<&str>, palette: Palette) -> AnyElement {
    let draft = draft.filter(|_| end.running);
    let quiet = (end.empty && draft.is_none()).then_some(if end.running {
        "Starting…"
    } else {
        "No steps recorded."
    });
    let outcome = end.outcome.as_deref().filter(|_| !end.running);
    v_flex()
        .w_full()
        .gap(px(6.))
        .text_size(px(13.))
        .line_height(px(20.))
        .when_some(quiet, |body, quiet| {
            body.child(div().text_color(palette.faint).child(quiet))
        })
        .when_some(draft, |body, draft| {
            body.child(div().text_color(palette.muted).child(draft.to_string()))
        })
        .when_some(outcome, |body, outcome| {
            body.child(
                v_flex()
                    .w_full()
                    .gap(px(4.))
                    .pt(px(4.))
                    .child(div().text_size(px(11.)).text_color(palette.faint).child("Result"))
                    .child(div().text_color(palette.muted).child(outcome.to_string())),
            )
        })
        .into_any_element()
}

/// What a failed start says when its error is not a sentence Nexus wrote. The raw words wait under Details.
pub const START_FAILED: &str = "This session didn't start. Try again, or copy the details for support.";

/// The line a failed start shows, and the raw words its Details hold: a sentence Nexus wrote shows as it is.
pub fn start_failure_words(error: &str) -> (&str, Option<&str>) {
    if written(error) {
        (error, None)
    } else {
        (START_FAILED, Some(error))
    }
}

// ponytail: "a sentence Nexus wrote" is one line that starts with a capital and ends with a full stop, with no `:`,
// backtick or brace. A start error typed as written or raw is the upgrade if this misreads one.
fn written(error: &str) -> bool {
    error.chars().next().is_some_and(char::is_uppercase)
        && error.ends_with('.')
        && !error.contains(['\n', ':', '`', '{', '}'])
}

/// A session that could not start: why in one sentence, with Copy, the raw words under Details when the sentence is
/// not the error itself (`details` open, `toggle` folds them), then Try again (`retry`) and Edit (`edit`).
pub fn start_failed(
    error: SharedString,
    details: bool,
    palette: Palette,
    retry: impl Click,
    edit: impl Click,
    toggle: impl Click,
) -> Div {
    let (line, raw) = start_failure_words(&error);
    let (line, raw) = (SharedString::from(line.to_string()), raw.map(str::to_string));
    // Copy takes the sentence and the raw words, as a tool error's Copy takes its detail.
    let copy: SharedString = match &raw {
        Some(raw) => format!("{line}\n\n{raw}").into(),
        None => line.clone(),
    };
    let action = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            // As the cloud row's buttons are (`cloud_view.rs`), so a test finds Try again and Edit.
            .debug_selector(move || id.into())
            .px(px(10.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(palette.border)
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .child(label)
    };
    v_flex()
        .gap(px(10.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(12.))
        .border_1()
        .border_color(palette.border)
        .child(
            h_flex()
                .gap(px(8.))
                .text_sm()
                .text_color(palette.destructive)
                .child(glyph(Lucide::CircleAlert, palette.destructive))
                .child(
                    div()
                        .debug_selector(|| "start-failed-text".into())
                        .flex_1()
                        .min_w(px(0.))
                        .child(line),
                )
                .child(nexus_desktop_ui::code_block::copy_button(copy, palette)),
        )
        .when_some(raw, |column, raw| {
            column
                .child(
                    h_flex()
                        .id("start-details")
                        .debug_selector(|| "start-details".into())
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .child(disclosure("start-details-chevron", details, palette.muted))
                        .child("Details")
                        .on_click(toggle),
                )
                .when(details, |column| {
                    column.child(
                        output_box(palette)
                            .debug_selector(|| "start-failed-detail".into())
                            .child(raw),
                    )
                })
        })
        .child(
            h_flex()
                .gap(px(8.))
                .child(action("start-retry", "Try again").on_click(retry))
                .child(action("start-edit", "Edit").on_click(edit)),
        )
}

#[cfg(test)]
mod start_failure_tests {
    use super::{START_FAILED, start_failure_words};

    #[test]
    fn a_sentence_nexus_wrote_shows_as_it_is_and_anything_else_goes_under_details() {
        for written in [
            "The account changed before the session could start.",
            "Choose a project on this computer to use a local provider.",
            "Antigravity could not start (exit 1).",
        ] {
            assert_eq!(start_failure_words(written), (written, None), "{written}");
        }
        for raw in [
            "error decoding response body: missing field `id` at line 1 column 2",
            "No such file or directory (os error 2)",
            "The session ended before it started: connection reset",
            "{\"code\":-32603,\"message\":\"Internal error\"}",
            "spawn failed.\nexit status 127.",
            "",
        ] {
            assert_eq!(start_failure_words(raw), (START_FAILED, Some(raw)), "{raw:?}");
        }
    }
}
