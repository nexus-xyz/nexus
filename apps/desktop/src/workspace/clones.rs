//! What a window keeps about clones and folders added on a computer: the one owner of the clone form (the sidebar's
//! Add a project popover and the new session's missing-repository dialog) and of the "A folder on <server>" field
//! with its clone. The project dialog, the missing-folder dialog, the new session's menu and the sidebar's server
//! rows all read it here, and ask it whether anything is running before they open, close or replace a form.
//!
//! The rules for a clone in flight live next to the forms (`clone_form.rs`, `server_folder.rs`): a clone that runs
//! keeps its form open, a lost reply blocks a retry (the host may have cloned), and a refusal from git can be tried
//! again.

use super::clone_form::CloneForm;
use super::server_folder::ServerFolder;

#[derive(Default)]
pub(super) struct Clones {
    /// This computer's clone form, in the Add a project popover or the missing-repository dialog.
    pub(super) form: Option<CloneForm>,
    /// The "A folder on <server>" field under a server's head, in the sidebar or in the new session's menu.
    pub(super) server: Option<ServerFolder>,
}

impl Clones {
    /// Whether a clone from this computer's form is running: its result comes back to the window (`windows.rs`).
    pub(super) fn window_cloning(&self) -> bool {
        self.form.as_ref().is_some_and(|form| form.running.is_some())
    }

    /// Whether a clone from the server field is running.
    pub(super) fn server_cloning(&self) -> bool {
        self.server.as_ref().is_some_and(|folder| folder.cloning())
    }

    /// Whether the server field is adding a folder or cloning.
    pub(super) fn server_busy(&self) -> bool {
        self.server
            .as_ref()
            .is_some_and(|folder| folder.adding || folder.cloning())
    }

    /// Close both forms, as when the project dialog opens, closes or changes machine.
    pub(super) fn clear(&mut self) {
        self.form = None;
        self.server = None;
    }

    /// Whether anything is being added or cloned, here or on a server.
    pub(super) fn busy(&self) -> bool {
        self.window_cloning() || self.server_busy()
    }
}
