//! State without a view, one owner per domain (`ARCHITECTURE.md`). A model is a GPUI `Entity` that changes only
//! through its own methods. Models never reach into `workspace`, `features`, `pages` or `side`: this crate uses only
//! the services crate below it, and the app re-exports it as `crate::models`.

// Moved from the app as they were, under the shared crates' stricter clippy (`-D warnings` in the crates job). The
// style lints below are the app's, left for follow-ups so this move stays a move.
#![allow(clippy::manual_split_once, clippy::unnecessary_sort_by)]

/// The Assistant's conversation, which the browser app shares.
pub use nexus_assistant::pane as agent;
pub use nexus_desktop_transcript::agent_questions;
pub mod attached_files;
pub mod bot_cron;
pub mod bot_github;
pub mod bot_linear;
pub mod bot_run_stops;
pub mod bot_run_workers;
pub mod bot_runs;
pub mod bot_schedule;
pub mod bot_slack;
pub mod bot_trigger_edit;
pub mod bot_trigger_rows;
pub mod bots;
pub mod bots_menu;
pub mod bots_rows;
pub mod bots_run_state;
pub mod bots_triggers;
pub mod code_blocks;
pub use nexus_session_types::code_picker;
pub use nexus_session_types::code_sessions;
pub mod code_turns;
pub use nexus_session_types::effort;
pub mod gateway_project_delete;
pub mod gateway_projects;
pub use nexus_desktop_inbox::rules as inbox;
pub use nexus_desktop_transcript::inbox_message;
pub mod link_retry;
pub mod local_clone;
pub use nexus_desktop_values::page_id;
pub use nexus_session_types::mention_text;
pub mod permission_rules;
pub use nexus_session_types::plain_project;
pub mod plan_book;
pub mod project_create;
pub mod project_import;
pub mod project_memory_grant_writes;
pub mod project_memory_grants;
pub mod project_memory_settings;
pub mod project_part_writes;
pub mod project_parts;
pub mod project_parts_parse;
pub mod project_repo_base;
pub mod project_repo_edit;
pub mod project_store;
pub mod project_writes;
pub mod projects_mode;
pub use nexus_desktop_transcript::prompt_history;
pub use nexus_desktop_transcript::stacked_replies;
pub use nexus_desktop_transcript::subagent_rows;
pub use nexus_desktop_transcript::voice_summary;
pub use nexus_session_types::queued_edit;
pub use nexus_session_types::slash;
