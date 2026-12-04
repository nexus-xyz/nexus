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
use gpui_kit::{App, Entity, Subscription};

#[derive(Default)]
pub(super) struct Clones {
    /// This computer's clone form, in the Add a project popover or the missing-repository dialog, with the window's
    /// subscriptions to it.
    form: Option<(Entity<CloneForm>, [Subscription; 2])>,
    /// The "A folder on <server>" field under a server's head, in the sidebar or in the new session's menu, with the
    /// window's subscriptions to it.
    server: Option<(Entity<ServerFolder>, [Subscription; 2])>,
}

impl Clones {
    /// This computer's clone form, while it is open.
    pub(super) fn form(&self) -> Option<&Entity<CloneForm>> {
        self.form.as_ref().map(|(form, _)| form)
    }

    /// Open `form`, replacing the one open, with the window's subscriptions to it.
    pub(super) fn open_form(&mut self, form: Entity<CloneForm>, subscriptions: [Subscription; 2]) {
        self.form = Some((form, subscriptions));
    }

    pub(super) fn close_form(&mut self) {
        self.form = None;
    }

    /// Whether a clone from this computer's form is running: its result comes back to the window (`windows.rs`).
    pub(super) fn window_cloning(&self, cx: &App) -> bool {
        self.form().is_some_and(|form| form.read(cx).running.is_some())
    }

    /// The server field, while it is open.
    pub(super) fn server(&self) -> Option<&Entity<ServerFolder>> {
        self.server.as_ref().map(|(folder, _)| folder)
    }

    /// Open `folder`, replacing the one open, with the window's subscriptions to it.
    pub(super) fn open_server(&mut self, folder: Entity<ServerFolder>, subscriptions: [Subscription; 2]) {
        self.server = Some((folder, subscriptions));
    }

    pub(super) fn close_server(&mut self) {
        self.server = None;
    }

    /// Whether a clone from the server field is running.
    pub(super) fn server_cloning(&self, cx: &App) -> bool {
        self.server().is_some_and(|folder| folder.read(cx).cloning())
    }

    /// Whether the server field is adding a folder or cloning.
    pub(super) fn server_busy(&self, cx: &App) -> bool {
        self.server().is_some_and(|folder| folder.read(cx).busy())
    }

    /// Close both forms, as when the project dialog opens, closes or changes machine.
    pub(super) fn clear(&mut self) {
        self.form = None;
        self.server = None;
    }

    /// Whether anything is being added or cloned, here or on a server.
    pub(super) fn busy(&self, cx: &App) -> bool {
        self.window_cloning(cx) || self.server_busy(cx)
    }
}
