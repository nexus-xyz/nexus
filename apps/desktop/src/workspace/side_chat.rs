//! The window's side of its side chats (`crates/nexus-desktop-side-chat`): opening and binding one beside a session,
//! creating one, keeping them across a window's closure, their dictation and their budget. The window is each side
//! chat's host (`host.rs`).
mod budget;
mod creation;
mod host;
mod retention;
mod workspace;
use super::{View, Workspace};
pub(in crate::workspace) use creation::Creation;
use gpui_kit::*;
use nexus_desktop_side_chat::host::SideHost;
pub(in crate::workspace) use nexus_desktop_side_chat::{RetainedChat, SideChat, SideEvent, side_question};
pub(in crate::workspace) use retention::RetainedSides;
use std::collections::HashMap;

#[cfg(test)]
mod lifecycle_tests;
