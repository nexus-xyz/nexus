//! The tools of a Code session's side pane (`workspace/side_pane.rs` holds the pane): Changes, Files, Terminal and
//! Browser, each a view of the session's folder that works whether this build or the Nexus app runs the session.
//!
//! Moved from `apps/desktop/src/side/` (`apps/desktop/ARCHITECTURE.md`, step 8). The app keeps `crate::side` through a
//! re-export in `main.rs`.

// A writing open of the Code sessions' store waits for a running session's write lock (clippy.toml).
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
// Tests start git and write the store as a running session does, as the app's tests do (`apps/desktop/src/main.rs`).
#![cfg_attr(test, allow(clippy::disallowed_methods))]
// Lints the moved code already had: the app's clippy run never denied them. Fix them in their own PRs.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::field_reassign_with_default,
    clippy::items_after_test_module,
    clippy::needless_return,
    clippy::single_match,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

// The app's names for the base and feature crates, so the moved code keeps its `crate::` paths.
#[rustfmt::skip]
#[allow(unused_imports)]
use nexus_desktop_sessions::{code, code_media, code_run, editor_choice, machines};
#[rustfmt::skip]
#[allow(unused_imports)]
use nexus_desktop_services::{self as services, app_id, attachments, notify, paths};
#[rustfmt::skip]
#[allow(unused_imports)]
use nexus_desktop_ui::{self as ui, external_link, file_icons, frost, motion, palette, shortcut_label, tokens};
use nexus_desktop_command_tray as command_tray;
use nexus_desktop_gateway::{self as gateway, backend};
use nexus_desktop_pages as pages;
use nexus_desktop_setup as setup;
use nexus_desktop_web as web;

pub mod browser;
pub mod changes;
mod changes_filter;
pub mod commit_pick;
mod diff_pane;
pub mod file_chips;
pub mod file_lifetime;
pub mod file_peek;
pub mod file_view;
pub mod files;
pub mod folder;
mod git_identity;
mod language_server;
pub mod pdf;
pub mod pdf_anchor;
pub mod pdf_blocks;
mod pdf_citation;
mod pdf_citation_check;
pub mod pdf_disk_cache;
pub mod pdf_engine;
pub mod pdf_export;
mod pdf_export_fonts;
mod pdf_export_syntax;
pub mod pdf_find;
mod pdf_history;
pub mod pdf_import;
mod pdf_labels;
pub mod pdf_layout;
pub mod pdf_notes;
mod pdf_notes_export;
mod pdf_onepage;
mod pdf_outline;
mod pdf_preview;
pub mod pdf_reading;
pub mod pdf_running;
pub mod pdf_theme;
mod pdf_words;
pub mod reader;
pub use crate::code_media::server;
pub mod shared_terminals;
pub mod terminal;
pub mod terminals;
pub(crate) mod well;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::code::Block;
use crate::palette::Palette;
pub use crate::ui::pane_parts::{INSET, empty_state, error_note, icon_button, icon_button_when};

/// Where Changes and Files read: a folder on this computer, or a server's session or project (`server.rs`).
#[derive(Clone)]
pub enum Place {
    Here(Result<folder::Folder, String>),
    Server(server::ServerPlace),
}

/// A tool's message where its content would be: an empty state or an error, centred in the tool as macOS and Linear
/// place theirs.
pub fn note(text: impl Into<SharedString>, palette: Palette) -> Div {
    empty_state(None, None, text, palette)
}

/// A text field's fill on the pane: white on light grey, a step up from the pane in dark. No ring: the fill is the
/// edge.
pub fn field_fill(palette: Palette) -> Hsla {
    if palette.dark { palette.selected } else { palette.raised }
}

/// A choice among a few, as a text chip: filled while chosen.
pub fn chip(id: impl Into<ElementId>, label: &'static str, chosen: bool, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(26.))
        .px(px(9.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .text_size(px(12.5))
        .cursor_pointer()
        .when(chosen, |chip| chip.bg(palette.selected).text_color(palette.foreground))
        .when(!chosen, |chip| {
            chip.text_color(palette.muted)
                .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
        })
        .child(label)
}

/// The last local address (`http://localhost:3000`) the session's agent wrote or ran into: likely its dev server.
pub fn latest_local_url(blocks: &[Block]) -> Option<String> {
    blocks.iter().rev().find_map(|block| {
        let text = match block {
            Block::Text(text) => text.as_str(),
            Block::Tool { summary, .. } => summary.as_str(),
            _ => return None,
        };
        local_urls(text).last().cloned()
    })
}

/// Every local address the session's agent wrote or ran into, newest first, each once: its dev servers.
pub fn session_urls(blocks: &[Block]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for block in blocks.iter().rev() {
        let text = match block {
            Block::Text(text) => text.as_str(),
            Block::Tool { summary, .. } => summary.as_str(),
            _ => continue,
        };
        for url in local_urls(text).into_iter().rev() {
            if !found.contains(&url) {
                found.push(url);
            }
        }
    }
    found
}

fn local_urls(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for start in ["http://localhost", "http://127.0.0.1", "http://0.0.0.0"] {
        let mut rest = text;
        while let Some(at) = rest.find(start) {
            let url: String = rest[at..]
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '`' | '"' | '\'' | ')' | '>' | ']' | ','))
                .collect();
            let url = url.trim_end_matches(['.', ':']).replace("0.0.0.0", "localhost");
            found.push((at + text.len() - rest.len(), url));
            rest = &rest[at + start.len()..];
        }
    }
    found.sort();
    found.into_iter().map(|(_, url)| url).collect()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use gpui_kit::component::v_flex;

    use super::*;

    #[test]
    fn the_latest_local_address_is_the_dev_server() {
        let blocks = vec![
            Block::Text("Started at http://localhost:3000.".into()),
            Block::Text("Now `http://127.0.0.1:5173/app` and nothing else".into()),
            Block::User {
                seq: 1,
                at: 0,
                text: "open http://localhost:9999".into(),
                from: None,
                rewound: false,
                images: 0,
                image_data: Vec::new(),
            },
        ];
        assert_eq!(latest_local_url(&blocks).as_deref(), Some("http://127.0.0.1:5173/app"));
        assert_eq!(latest_local_url(&blocks[..1]).as_deref(), Some("http://localhost:3000"));
        assert_eq!(latest_local_url(&[Block::Text("none".into())]), None);
        assert_eq!(
            session_urls(&blocks),
            ["http://127.0.0.1:5173/app", "http://localhost:3000"],
            "newest first, the person's messages left out"
        );
    }

    /// A text field over a tool's error, as the composer or the commit message sits beside the Changes tab, both in an
    /// element that tracks the focus, as the workspace does (`workspace/mod.rs`, its `track_focus`).
    struct ErrorProbe {
        field: Entity<gpui_kit::component::input::InputState>,
        focus: FocusHandle,
    }

    impl Render for ErrorProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let palette = Palette::for_choice(crate::palette::ThemeChoice::Light, WindowAppearance::Light);
            v_flex()
                .size_full()
                .track_focus(&self.focus)
                .child(
                    div()
                        .h(px(30.))
                        .child(gpui_kit::component::input::Input::new(&self.field)),
                )
                .child(error_note("probe-error", PROBE_ERROR, palette))
        }
    }

    const PROBE_ERROR: &str = "patch line 53: hunk ended before its declared line counts";

    #[gpui_kit::test]
    fn error_note_text_copies_with_the_copy_keys_while_a_field_had_focus(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.add_window(|window, cx| {
            let probe = cx.new(|cx| {
                let field = cx.new(|cx| gpui_kit::component::input::InputState::new(window, cx));
                field.update(cx, |field, cx| field.focus(window, cx));
                ErrorProbe {
                    field,
                    focus: cx.focus_handle(),
                }
            });
            gpui_kit::base::Root::new(probe, window, cx)
        });
        let probe = window.update(cx, |root, _, _| root.view().clone()).unwrap();
        let probe = probe.downcast::<ErrorProbe>().unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let field_focused =
            |window: &Window, cx: &App| probe.read(cx).field.read(cx).focus_handle(cx).is_focused(window);
        // Settle the activation first: GPUI Kit 1.0 ends a selection when the window's active state changes, and the
        // test platform reports it on the next tick, which would land mid-drag.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(field_focused(window, cx), "the field starts with the focus");
        });
        let text = cx.debug_bounds("error-note").expect("the error is drawn");
        let (start, end) = (
            text.origin + point(px(1.), px(5.)),
            point(text.right() - px(1.), text.bottom() - px(5.)),
        );
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert_eq!(gpui_kit::base::TextSelection::selected_text(window, cx), PROBE_ERROR);
            assert!(!field_focused(window, cx), "the press took the focus from the field");
        });
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" });
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
                Some(PROBE_ERROR)
            )
        });
    }
}
