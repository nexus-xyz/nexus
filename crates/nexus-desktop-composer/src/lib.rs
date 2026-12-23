//! The composer: the prompt box's state, its view and its cached drawing, the model panel's state, and the rules for
//! the strip under the box. What it draws comes from its host (the app's `Workspace::render_composer`), so nothing here
//! names a window type.

pub use nexus_desktop_transcript::answer_footer;
pub mod artifact_chip_menu;
pub mod attachment_chips;
pub mod cache;
pub use nexus_desktop_transcript::file_card;
mod frame;
pub use nexus_desktop_transcript::marks;
pub mod mention;
pub mod menu;
pub use nexus_desktop_transcript::message_actions;
pub mod message_editor;
pub use nexus_desktop_transcript::message_versions;
pub mod parked_draft;
mod passing_note;
pub mod picker;
pub mod sent_files;
pub mod skills_menu;
pub mod slash_menu;
/// The strip's rules, at their old path: they moved to `nexus-desktop-ui`, which builds for the browser too.
pub use nexus_desktop_ui::composer_strip as strip;
/// A session's state as a shape, at its old path: it moved to `nexus-desktop-ui`, which builds for the browser too.
pub use nexus_desktop_ui::status_marks;
pub mod text_keys;
pub use nexus_desktop_transcript::row_ids;
pub use nexus_desktop_transcript::tool_input;
pub use nexus_desktop_transcript::tool_rows;
pub use nexus_desktop_transcript::transcript;
pub use nexus_desktop_transcript::transcript_block;
pub use nexus_desktop_transcript::transcript_lines;
pub mod user_message;

pub use frame::{ComposerEvent, ComposerFrame, ComposerLayout, ComposerState, ComposerView};
pub use passing_note::PASSING_NOTE_FOR;

/// The composer's placeholder when nothing better is suggested.
pub const PLACEHOLDER: &str = "Build anything, / for skills, @ for context";

/// A row of the model panel: an agent and its model.
pub type LaunchRow = nexus_session_types::code_picker::Row<nexus_session_types::event::SessionAgent>;
