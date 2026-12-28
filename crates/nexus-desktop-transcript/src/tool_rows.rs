//! A tool call's row in a transcript, shared by a session (`code_view.rs`) and a side chat: its mark, its verb before
//! and after it ran, an MCP tool's app and words, and what an approval's line says once answered. The words are
//! `nexus_view_models::tool_words`.

use std::borrow::Cow;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::fold_rows::tool_icon;
use nexus_desktop_ui::palette::Palette;
use nexus_view_models::tool_words;
pub use nexus_view_models::tool_words::{answered as answered_label, ask as ask_verb, ask_line, mcp_tool};

/// What a tool does, as a verb; other tools keep their name.
pub fn tool_verb(name: &str) -> SharedString {
    shared(tool_words::verb(name))
}

/// What a finished call did, in the past tense the fold heads use ("Ran", "Edited"); other tools keep their name.
pub fn tool_done_verb(name: &str) -> SharedString {
    shared(tool_words::done(name))
}

fn shared(words: Cow<'static, str>) -> SharedString {
    match words {
        Cow::Borrowed(words) => words.into(),
        Cow::Owned(words) => words.into(),
    }
}

/// The corners of a step row and of its hover fill.
const STEP_RADIUS: f32 = 6.;

/// A tool call's step row: its icon 14, its verb in muted words ("Ran" once `done`, "Run"
/// before), and what it was called on in mono 13; facts the caller adds sit at the right edge, faint and tabular.
pub fn tool_row(
    id: (&'static str, usize),
    icon: impl IntoElement,
    name: &str,
    summary: &str,
    running: bool,
    palette: Palette,
) -> Stateful<Div> {
    // A call still running says so with a band of light across its verb, as Zeron's tool titles do.
    let verb = if running {
        nexus_desktop_ui::motion::shimmer("verb", tool_verb(name), palette.muted, palette.strong).into_any_element()
    } else {
        div()
            .text_color(palette.muted)
            .child(tool_done_verb(name))
            .into_any_element()
    };
    step_row(id, icon, verb, summary, palette)
}

/// A step's row, a tool call's or another (a watched command ending): its icon 14, its words, then `summary` in mono
/// 13. A row under a fold that already says the words passes none. Its fill fades in under the pointer; facts the caller adds sit at the right edge.
pub fn step_row(
    id: (&'static str, usize),
    icon: impl IntoElement,
    verb: impl Into<Option<AnyElement>>,
    summary: &str,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .relative()
        .w_full()
        .min_h(px(28.))
        .px(px(8.))
        .mx(px(-8.))
        .gap(px(8.))
        .rounded(px(STEP_RADIUS))
        .text_size(px(14.))
        // The fill fades in and out over `motion::HOVER`, under the row's content (`motion/hover.rs`).
        .child(nexus_desktop_ui::motion::hover_fill(
            "hover",
            palette.hover,
            STEP_RADIUS,
        ))
        .child(
            div()
                .size(px(14.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon),
        )
        .children(verb.into().map(|verb| div().flex_none().child(verb)))
        .when(!summary.is_empty(), |row| {
            row.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font_family("Geist Mono")
                    .text_size(px(13.))
                    .text_color(palette.foreground)
                    .child(summary.to_string()),
            )
        })
}

/// A failed step's first way on (canon `canon_transcript.py`, "Failed: the last lines").
pub const ASK_TO_FIX: &str = "Ask the agent to fix it";

/// What Ask the agent to fix it sends: the step, and its error as the agent printed it.
pub fn fix_request(name: &str, summary: &str, error: &str) -> String {
    let step = match summary.trim() {
        "" => tool_done_verb(name).to_string(),
        summary => format!("{} {summary}", tool_done_verb(name)),
    };
    format!("This step failed: {step}\n\n```\n{}\n```\n\nFix it.", error.trim_end())
}

/// A tool's icon by its kind (`workbench/tool-row.tsx`'s `toolKind`).
/// An MCP tool gets the MCP mark, retaining the raw server identity in the adjacent label.
pub fn tool_mark(name: &str, palette: Palette) -> AnyElement {
    let app = mcp_tool(name).and_then(|tool| tool.app_name());
    if app == Some("Nexus") {
        return crate::marks::maker_mark("nexus", 14., palette);
    }
    match app.and_then(nexus_desktop_ui::assets::connector) {
        Some((path, color)) => svg()
            .path(path)
            .size(px(14.))
            .flex_none()
            .text_color(color.unwrap_or(palette.foreground))
            .into_any_element(),
        None => glyph(tool_icon(name), palette.faint).into_any_element(),
    }
}

#[cfg(test)]
#[path = "tool_rows_tests.rs"]
mod tests;
