//! A Code session's transcript: what its log says ([`read`], [`code_blocks`]), how its work folds ([`code_folds`]), and
//! its rows as Desktop draws them. A view that owns a conversation hosts it ([`transcript::TranscriptHost`]): Desktop's
//! side chat and bots, and the browser app. The session page draws with the same rows.
//!
//! No I/O, and nothing here needs this computer, so the crate builds for WebAssembly too. What a row needs from its
//! app, such as opening a file, it takes as a closure.

pub mod agent_questions;
pub mod answer_footer;
pub mod app_action_row;
pub mod attached_files;
pub mod code_blocks;
pub mod code_folds;
pub mod code_turns;
pub mod diff_fold;
pub mod file_card;
pub mod inbox_message;
pub mod marks;
pub mod mention_pills;
pub mod message_actions;
pub mod message_fold;
pub mod message_versions;
pub mod now_line;
pub mod permission_input;
pub mod prompt_history;
pub mod prompts;
pub mod read;
pub mod reading;
pub mod receipts;
pub mod rewind_card;
pub mod rows;
pub mod setup_row;
pub mod stacked_replies;
pub mod subagent_rows;
pub mod todo_bar;
pub mod tool_call;
pub mod tool_input;
pub mod tool_rows;
pub mod transcript;
pub mod transcript_block;
pub mod transcript_lines;
pub mod turn_footer;
pub mod user_message;
pub use nexus_session_types::voice_summary;
pub mod watched_row;

pub use nexus_desktop_ui::status_marks;
