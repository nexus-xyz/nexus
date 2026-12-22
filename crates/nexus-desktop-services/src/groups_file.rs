//! The sidebar's groups file (`project-groups.json`): one read, change and write of it at a time in the app, for every
//! window's save (`nexus-desktop-sidebar`'s `project_groups::save_at`) and an organization rename's move
//! ([`crate::org_rename`]). Without it, a save that runs while the move holds the file in memory is lost when the move
//! writes it.

use std::sync::{Mutex, MutexGuard};

/// The file's name in this build's own data folder.
pub const NAME: &str = "project-groups.json";

static WRITING: Mutex<()> = Mutex::new(());

/// Hold it from reading the groups file to writing it.
pub fn lock() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
