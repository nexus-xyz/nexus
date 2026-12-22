//! The plain data of Code sessions: what the workbench reports ([`event`]), how linked sessions nest
<<<<<<< HEAD
//! ([`session_tree`]), the rule for a session's name ([`session_name`]), how a streamed reply shows ([`reply_reveal`]),
//! and the small types those name.
=======
//! ([`session_tree`]), the rule for a session's name ([`session_name`]), what a plan's usage limit says ([`limit_stop`]), and the small
//! types those name.
>>>>>>> origin/estevao/protocol-limit-fast-name
//!
//! No I/O: nothing here reads files, runs processes or opens connections, so the crate builds for every target,
//! WebAssembly included. Desktop and the browser app share it. `nexus-workbench` re-exports each module at its old
//! path, and keeps the methods that touch the computer as extension traits (`SessionAgentExt`, `HostOfRepo`).

pub mod app_actions;
pub mod attention;
pub mod branch_changes;
pub mod event;
pub mod limit_stop;
pub mod placement;
pub mod reply_paragraphs;
pub mod reply_reveal;
pub mod session_choice;
pub mod session_name;
pub mod session_tree;
pub mod snooze;
pub mod source_host;
pub mod turn_files;
