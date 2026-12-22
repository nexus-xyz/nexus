//! The plain data of Code sessions: what the workbench reports ([`event`]), how linked sessions nest
//! ([`session_tree`]), the rule for a session's name ([`session_name`]), how a streamed reply shows ([`reply_reveal`]),
//! and the small types those name.
//!
//! No I/O: nothing here reads files, runs processes or opens connections, so the crate builds for every target,
//! WebAssembly included. Desktop and the browser app share it. `nexus-workbench` re-exports each module at its old
//! path, and keeps the methods that touch the computer as extension traits (`SessionAgentExt`, `HostOfRepo`).
//!
//! What the sidebar reads is here too: what a session asks of the person ([`attention`], [`limit_stop`]), its crew line
//! ([`crew_chips`], [`crew`]), a Code session and its project ([`code_sessions`], [`plain_project`]), its pickers'
//! values ([`picker_values`]) and a custom agent's artwork ([`profile_image`]).

pub mod app_actions;
pub mod branch_changes;
pub mod event;
pub mod placement;
pub mod reply_paragraphs;
pub mod reply_reveal;
pub mod session_choice;
pub mod session_name;
pub mod session_tree;
pub mod snooze;
pub mod source_host;
pub mod turn_files;

// What the sidebar reads.
pub mod attention;
pub mod code_sessions;
pub mod crew;
pub mod crew_chips;
pub mod limit_stop;
pub mod picker_values;
pub mod plain_project;
pub mod profile_image;
