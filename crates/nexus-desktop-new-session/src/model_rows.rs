//! The model panel's list items that are not a model or an agent: the headings, the empty line, the pinned note and the
//! gap. "Auto · any agent" and "More models" are New session's (`new_session_rows.rs`). The window draws the model and
//! agent rows.

use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::code_picker::Heading;

/// A heading's words.
pub fn heading_text(heading: Heading) -> &'static str {
    match heading {
        Heading::Auto => "Auto",
        Heading::Pinned => "Pinned",
        Heading::Source(source) => source.heading(),
    }
}

/// A heading over a group of rows.
pub fn render_heading(heading: Heading, palette: Palette) -> AnyElement {
    div()
        .flex_none()
        .w_full()
        .px(px(8.))
        .pt(px(8.))
        .pb(px(4.))
        .text_size(px(11.5))
        .text_color(palette.faint)
        .child(heading_text(heading))
        .into_any_element()
}

/// Why the list is empty: the `unread` agent has not listed its models, a search found nothing, Gateway's models are
/// still read, or no agent is installed here.
pub fn empty_text(searching: bool, plain: bool, unread: Option<&str>) -> SharedString {
    if let Some(agent) = unread {
        format!("{agent} has not listed its models yet.").into()
    } else if searching {
        "No model matches.".into()
    } else if plain {
        "Loading models…".into()
    } else {
        "No agent is installed here.".into()
    }
}

/// The empty list's line.
pub fn render_empty(searching: bool, plain: bool, unread: Option<&str>, palette: Palette) -> AnyElement {
    div()
        .w_full()
        .px(px(12.))
        .py(px(28.))
        .text_center()
        .text_size(px(13.))
        .text_color(palette.muted)
        .child(empty_text(searching, plain, unread))
        .into_any_element()
}

/// The active profile owns its model selection.
pub fn render_current_profile(name: &str, mark: AnyElement, palette: Palette) -> AnyElement {
    use nexus_desktop_ui::model_panel_parts::{RowParts, model_row, reason_line};

    let note = format!("{name} chooses its own model.");
    let selector = note.clone();
    gpui_kit::component::v_flex()
        .child(
            model_row(
                "current-profile",
                RowParts {
                    name: name.to_owned(),
                    runs_by: None,
                    mark: Some(mark),
                    badge: None,
                    picked: true,
                    cursor: true,
                },
                palette,
            )
            .cursor(CursorStyle::Arrow),
        )
        .child(
            div()
                .pl(px(8.))
                .debug_selector(move || selector.clone())
                .child(reason_line(note, palette)),
        )
        .into_any_element()
}

/// The note under Pinned while nothing is pinned.
pub fn render_pinned_note(palette: Palette) -> AnyElement {
    div()
        .w_full()
        .px(px(8.))
        .pb(px(6.))
        .text_size(px(12.))
        .text_color(palette.faint)
        .child("Pin a model to keep it here, with a digit to pick it.")
        .into_any_element()
}

/// The space between two groups.
pub fn render_gap() -> AnyElement {
    div().flex_none().h(px(6.)).into_any_element()
}

#[cfg(all(test, feature = "native"))]
#[path = "model_rows_tests.rs"]
mod tests;
