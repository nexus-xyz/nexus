//! Widgets, tokens, motion and formatting. No app state lives here.
//!
//! The crate also builds for WebAssembly, for the browser app (`apps/web`). There the modules that draw Code
//! sessions, machines and their cards are left out: they read `nexus-workbench` and `nexus-remote`, which are native.

pub mod actions;
pub mod aimed;
pub mod appearance;
pub mod art_glass;
pub mod artifact_refs;
pub mod assets;
pub mod attachments;
pub mod badge;
pub mod bounds;
pub mod buttons;
pub mod card_buttons;
pub mod card_edge;
pub mod chat_message;
pub mod chat_width;
pub mod cited_answers;
pub mod clipboard;
pub mod code_block;
pub mod colour_theme;
pub mod colour_theme_account;
mod colour_theme_builtin;
pub mod composer_marks;
pub mod composer_parts;
pub mod composer_strip;
#[cfg(not(target_family = "wasm"))]
pub mod crew_route;
pub mod dock_pieces;
pub mod external_link;
pub mod facet;
// About 900 KB of drawings: the browser app draws one plain icon for every file.
#[cfg(not(target_family = "wasm"))]
pub mod file_icons;
pub mod find_bar;
pub mod floating_dock;
pub mod fold_rows;
pub mod folder_motion;
pub mod foot_fade;
pub mod format;
pub mod found_mark;
pub mod frost;
pub mod gauge_popover;
pub mod glass;
#[cfg(test)]
mod gpui_view_reuse_tests;
pub mod i18n;
pub mod kit_theme;
pub mod library;
pub mod logo;
#[cfg(not(target_family = "wasm"))]
pub mod machine_view;
pub mod menu;
pub mod message_file;
pub mod message_image;
pub mod message_text;
pub mod minimap;
pub mod minimap_span;
pub mod model_panel_parts;
pub mod motion;
pub mod note_link;
pub mod open_window;
pub mod os_motion;
pub mod palette;
pub mod pane_parts;
pub mod panel_motion;
pub mod panel_state;
pub mod permission_cards;
pub mod platform;
pub mod profile_mark;
pub mod prose;
pub mod queue_drag;
pub mod queued_edit;
pub mod receipt_row;
pub mod remote_picture;
pub mod row_exit;
pub mod saved;
pub mod settings_fields;
pub mod short_links;
pub mod shortcut_label;
pub mod snooze;
#[cfg(any(test, feature = "test-support"))]
pub mod source_checks;
pub mod source_selection;
pub mod spoken;
pub mod stash_parts;
pub mod status_marks;
// It runs `open`/`xdg-open` through the workbench's process helper; the browser opens links with `open_url`.
#[cfg(not(target_family = "wasm"))]
pub mod system_opener;
pub mod terminal_grid;
pub mod theme_layout;
pub mod title_bar;
pub mod title_fade;
pub mod tokens;
pub mod tooltip;
pub mod usage_donut;
pub mod usage_summary;
pub mod where_fit;
pub mod window_head;
pub mod zoom;
