//! A chat's row in the sidebar, a section's head around its name, and "Show N more" under a list. The desktop app's
//! Workspace and the browser app draw them the same way; each adds its own menus and clicks. Moved from the app's
//! `workspace/chat_rows.rs` and `workspace/sidebar_sections.rs`.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::chat::SessionSummary;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::status_marks::status_mark;
use nexus_desktop_ui::tokens;
use nexus_session_types::code_sessions::Status;

use crate::rows::{ROW, SESSION_INDENT, group_head_frame, state_slot, thread_row};
use crate::view::{Sidebar, SidebarEvent};

/// Chat `session`'s row: its title, and at its end its ⋯ (`more`) while the pointer is on it or its menu is `menu_open`,
/// else the running mark while it answers. A chat at rest is done: no mark, as the canon's finished rows. Under a
/// group's head (`indented`) the indent sits inside the row, so its pill runs the full width. Hovering it reads the chat
/// ahead ([`SidebarEvent::PreloadChat`]); the host adds the click.
#[allow(clippy::too_many_arguments)]
pub fn chat_row(
    sb: &Sidebar,
    session: &SessionSummary,
    selected: bool,
    answering: bool,
    menu_open: bool,
    more: Option<AnyElement>,
    indented: bool,
    palette: Palette,
) -> Stateful<Div> {
    let state = if answering { Status::Running } else { Status::Idle };
    let actions_open = menu_open || sb.hovered_chat.as_deref() == Some(session.id.as_str());
    let tail = h_flex()
        .flex_none()
        .h_full()
        .items_center()
        .child(match more.filter(|_| actions_open) {
            Some(more) => more,
            None => state_slot((state == Status::Running).then(|| status_mark(&session.id, state, palette)))
                .into_any_element(),
        });
    let row = thread_row(
        SharedString::from(format!("chat-{}", session.id)),
        session.title.clone().into(),
        None,
        None,
        None,
        selected,
        false,
        true,
        None,
        palette,
    )
    .on_hover({
        let id = session.id.clone();
        sb.on(move |sb, hovered: &bool, _, cx| {
            if *hovered {
                sb.hovered_chat = Some(id.clone());
                // Reading the chat ahead is the window's work.
                cx.emit(SidebarEvent::PreloadChat(id.clone()));
            } else if sb.hovered_chat.as_ref() == Some(&id) {
                sb.hovered_chat = None;
            }
            cx.notify();
        })
    })
    .relative()
    .when(indented, |row| row.pl(px(SESSION_INDENT)))
    .child(tail)
    .role(gpui_kit::accesskit::Role::Button)
    .aria_label(session.title.clone());
    focusable(row, palette)
}

/// A section's head (`section-<id>`), with no name yet: the host puts in its name or the rename field, its marks and
/// its actions. It fills under the pointer; a click on it is the host's (it folds the section).
pub fn section_head(id: &str, palette: Palette) -> Stateful<Div> {
    let selector = format!("section-{id}");
    group_head_frame(palette)
        // The section keeps the frame's gap over it, outside its drop light.
        .mt_0()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .relative()
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .hover(|style| style.bg(palette.hover))
}

/// "Show N more" under a list (a project's or a section's), in the rows' column.
pub fn show_more_link(id: String, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .h(px(ROW))
        .pl(px(SESSION_INDENT))
        .text_size(px(12.5))
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(|style| style.text_color(palette.foreground))
}

#[cfg(test)]
#[path = "chat_rows_tests.rs"]
mod tests;
