//! Add a project's own view: it owns the mode, the chosen computer and its menu, the typed repository, the folder
//! field and the focus. The window gives it the servers and this computer's folder reader when it opens; the dialog
//! follows the servers' changes itself. It sends `ProjectDialogEvent`, and the window answers. The clone forms stay in
//! `clones`: the window opens them on `OpenForms` and hands them back ([`ProjectDialog::forms_opened`]); the dialog
//! holds them weakly.

use std::rc::Rc;
use std::sync::Arc;

use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_remote::machine::Status;
use serde_json::json;

use super::browser::{BrowserEvent, Fetch, FolderBrowser};
use super::{pick_project_folder, target_ready};
use crate::machines::{Machines, ServerView};
use crate::workspace::clone_form::CloneForm;
use crate::workspace::server_folder::{ServerClone, ServerFolder};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::workspace) enum Mode {
    Folder,
    Clone,
}

/// What the dialog asks of its window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum ProjectDialogEvent {
    /// Close, Cancel, Esc or a press outside: the window closes the dialog unless something runs.
    Close,
    /// Manage computers, or a computer's fix in its settings: the window closes the dialog and opens them.
    OpenSettings,
    /// Clone on this computer (None) or a server: the window opens that clone form and hands it back.
    OpenForms(Option<String>),
    /// Another computer: the window closes the clone forms.
    ClearForms,
    /// Clone now, from this computer's form or the server's.
    StartClone { remote: bool },
    /// Add the folder field's folder, or open it when it is a project already.
    AddFolder,
}

/// A clone form the window opened for the dialog.
#[derive(Clone)]
pub(in crate::workspace) enum DialogForm {
    Here(WeakEntity<CloneForm>),
    Server(WeakEntity<ServerFolder>),
}

pub(in crate::workspace) struct ProjectDialog {
    pub(super) machine: Option<String>,
    pub(super) mode: Mode,
    /// The computer menu is open.
    pub(super) computers: bool,
    pub(super) cursor: usize,
    pub(super) scroll: ScrollHandle,
    /// The repository typed in Clone, kept across a change of computer.
    source: String,
    /// The folder field, in Folder mode.
    pub(super) browser: Option<Entity<FolderBrowser>>,
    /// A folder is being added.
    pub(super) adding: bool,
    pub(super) controls: [FocusHandle; 9],
    restore: Option<FocusHandle>,
    /// The servers, as the machine registry last said.
    pub(super) servers: Vec<ServerView>,
    /// How this window reads this computer's folders; None: it has no local runner.
    local: Option<Fetch>,
    /// The clone form the window handed in for the chosen computer.
    form: Option<DialogForm>,
    /// Asked the window for the forms; when they come, the focus goes to this mode's tab rather than the first field.
    keep_tab: bool,
    _browser_events: Option<Subscription>,
    _server_changes: Task<()>,
}

impl EventEmitter<ProjectDialogEvent> for ProjectDialog {}

// Stable handles for keyboard navigation, including controls drawn as native GPUI divs.
pub(super) const COMPUTER: usize = 0;
pub(super) const CLOSE: usize = 1;
pub(super) const FOLDER_TAB: usize = 2;
pub(super) const CLONE_TAB: usize = 3;
pub(super) const SUBMIT: usize = 4;
pub(super) const CHOOSE: usize = 5;
pub(super) const RECOVER: usize = 6;
pub(super) const CANCEL: usize = 7;
pub(super) const BROWSE: usize = 8;

impl ProjectDialog {
    /// The dialog on `machine` (None: this computer), on its folder field, focused.
    pub(in crate::workspace) fn new(
        machine: Option<String>,
        servers: Vec<ServerView>,
        local: Option<Fetch>,
        machines: Arc<Machines>,
        restore: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let server_changes = cx.spawn(async move |this, cx| {
            let mut changes = machines.subscribe();
            while let Some(change) = changes.next().await {
                // Streamed text alone changes no server.
                let mut streamed = change.streamed;
                while let Ok(change) = changes.try_recv() {
                    streamed &= change.streamed;
                }
                if streamed {
                    continue;
                }
                let servers = machines.servers();
                if this
                    .update(cx, |dialog, cx| {
                        dialog.servers = servers;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut dialog = Self {
            machine,
            mode: Mode::Folder,
            computers: false,
            cursor: 0,
            scroll: ScrollHandle::new(),
            source: String::new(),
            browser: None,
            adding: false,
            controls: std::array::from_fn(|_| cx.focus_handle()),
            restore,
            servers,
            local,
            form: None,
            keep_tab: false,
            _browser_events: None,
            _server_changes: server_changes,
        };
        dialog.set_mode(Mode::Folder, false, window, cx);
        dialog
    }

    /// Where the focus goes back when the dialog closes.
    pub(in crate::workspace) fn restore(&self) -> Option<FocusHandle> {
        self.restore.clone()
    }

    pub(in crate::workspace) fn machine(&self) -> Option<&str> {
        self.machine.as_deref()
    }

    pub(super) fn server(&self) -> Option<&ServerView> {
        let id = self.machine.as_deref()?;
        self.servers.iter().find(|server| server.id == id)
    }

    /// Whether the chosen computer can take a folder now, or a clone when `clone`.
    pub(super) fn target_ready(&self, clone: bool) -> bool {
        target_ready(
            self.machine.is_some(),
            self.local.is_some(),
            self.server().map(|server| &server.status),
            clone,
        )
    }

    /// This computer's clone form, while the window keeps it open.
    pub(super) fn here_form(&self) -> Option<Entity<CloneForm>> {
        match self.form.as_ref()? {
            DialogForm::Here(form) => form.upgrade(),
            DialogForm::Server(_) => None,
        }
    }

    /// The server's field, while the window keeps it open.
    fn server_form(&self) -> Option<Entity<ServerFolder>> {
        match self.form.as_ref()? {
            DialogForm::Server(folder) => folder.upgrade(),
            DialogForm::Here(_) => None,
        }
    }

    /// Reads the server's clone form, while it shows.
    pub(super) fn server_clone<'a>(&self, cx: &'a App) -> Option<&'a ServerClone> {
        self.server_form()?.read(cx).clone.as_ref()
    }

    /// A folder is being added, or a clone runs from the dialog's form.
    pub(in crate::workspace) fn busy(&self, cx: &App) -> bool {
        self.adding
            || self.here_form().is_some_and(|form| form.read(cx).running.is_some())
            || self.server_form().is_some_and(|folder| folder.read(cx).busy())
    }

    /// The Repository field of the open clone form, on this computer or a server.
    fn clone_source(&self, cx: &App) -> Option<Entity<InputState>> {
        self.here_form()
            .map(|form| form.read(cx).source.clone())
            .or_else(|| self.server_clone(cx).map(|form| form.source.clone()))
    }

    /// The mode's fields, in Tab's order.
    pub(super) fn inputs(&self, cx: &App) -> Vec<Entity<InputState>> {
        match (self.machine.is_some(), self.mode) {
            (_, Mode::Folder) => self
                .browser
                .as_ref()
                .filter(|_| self.target_ready(false))
                .map(|browser| vec![browser.read(cx).input.clone()])
                .unwrap_or_default(),
            (false, Mode::Clone) => self
                .here_form()
                .map(|form| {
                    let form = form.read(cx);
                    vec![form.source.clone(), form.parent.clone()]
                })
                .unwrap_or_default(),
            (true, Mode::Clone) => self
                .server_clone(cx)
                .map(|form| vec![form.source.clone(), form.parent.clone()])
                .unwrap_or_default(),
        }
    }

    /// Whether the clone form for the chosen computer is missing: the window opens it on `OpenForms`.
    fn forms_missing(&self, cx: &App) -> bool {
        match self.machine {
            None => self.here_form().is_none(),
            Some(_) => self.server_clone(cx).is_none(),
        }
    }

    /// Where the folder field starts on `machine`: the folder its last clone went under, else its home folder.
    fn folder_start(machine: Option<&str>) -> String {
        let parent = crate::paths::clone_parent(machine).unwrap_or_else(|| "~".into());
        format!("{}/", parent.trim_end_matches('/'))
    }

    /// How the folder field reads the chosen computer's folders: None when it cannot (a host without `wb_dirs`, a
    /// window with no local runner).
    fn folder_fetch(&self) -> Option<Fetch> {
        let Some(machine) = self.machine.clone() else {
            return self.local.clone();
        };
        let server = self.server()?;
        // A connected host says what it offers. One still connecting is asked, and an older host's refusal turns the
        // list off (`browser.rs`).
        if let Status::Connected { host, .. } = &server.status
            && !host.features.iter().any(|f| f == nexus_workbench::dirs::FEATURE)
        {
            return None;
        }
        Some(Rc::new(move |path: String| {
            let call = crate::machines::get().call(&machine, "wb_dirs", json!({ "path": path }));
            async move {
                let value = call.await.map_err(|_| "The server's answer was lost.".to_string())??;
                serde_json::from_value(value).map_err(|error| error.to_string())
            }
            .boxed_local()
        }))
    }

    fn new_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fetch = self.folder_fetch();
        let start = Self::folder_start(self.machine.as_deref());
        let browser = cx.new(|cx| FolderBrowser::new(start, fetch, window, cx));
        let events = cx.subscribe_in(
            &browser,
            window,
            |this, _, event: &BrowserEvent, window, cx| match event {
                BrowserEvent::Submit => this.submit(window, cx),
            },
        );
        self.browser = Some(browser);
        self._browser_events = Some(events);
    }

    /// Switches to Folder or Clone, keeping the computer. The focus goes to the mode's first field, or to its tab when
    /// `keep_tab`. Clone asks the window for its form first, and the focus moves once the form comes.
    pub(super) fn set_mode(&mut self, mode: Mode, keep_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        let mut asked = false;
        match mode {
            Mode::Folder if self.browser.is_none() => self.new_browser(window, cx),
            Mode::Clone if self.target_ready(true) && self.forms_missing(cx) => {
                cx.emit(ProjectDialogEvent::OpenForms(self.machine.clone()));
                asked = true;
            }
            _ => {}
        }
        self.mode = mode;
        self.computers = false;
        if asked {
            self.keep_tab = keep_tab;
        } else {
            self.fill_source(window, cx);
            self.focus_after_mode(keep_tab, window, cx);
        }
        cx.notify();
    }

    /// The window opened the clone form asked for (`OpenForms`), or none: the dialog shows it, puts the repository
    /// typed before in it, and moves the focus as the mode change asked.
    pub(in crate::workspace) fn forms_opened(
        &mut self,
        form: Option<DialogForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.form = form;
        self.fill_source(window, cx);
        let keep_tab = std::mem::take(&mut self.keep_tab);
        self.focus_after_mode(keep_tab, window, cx);
        cx.notify();
    }

    /// In Clone, an empty Repository gets the repository typed on the computer before.
    fn fill_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Clone || self.source.is_empty() {
            return;
        }
        if let Some(input) = self.clone_source(cx)
            && input.read(cx).value().is_empty()
        {
            let source = self.source.clone();
            input.update(cx, |input, cx| input.set_value(source, window, cx));
        }
    }

    fn focus_after_mode(&self, keep_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_field(window, cx);
        if keep_tab {
            self.focus_tab(window, cx);
        }
    }

    fn focus_tab(&self, window: &mut Window, cx: &mut App) {
        self.controls[if self.mode == Mode::Folder {
            FOLDER_TAB
        } else {
            CLONE_TAB
        }]
        .focus(window, cx);
    }

    /// The focus goes to the mode's first field, else to its tab.
    fn focus_field(&self, window: &mut Window, cx: &mut App) {
        if let Some(input) = self.inputs(cx).first() {
            input.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.focus_tab(window, cx);
        }
    }

    pub(super) fn toggle_computers(&mut self, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        self.computers = !self.computers;
        self.cursor = self
            .machine
            .as_deref()
            .and_then(|id| self.servers.iter().position(|server| server.id == id))
            .map_or(0, |index| index + 1);
        cx.notify();
    }

    pub(super) fn close_computers(&mut self, cx: &mut Context<Self>) {
        self.computers = false;
        cx.notify();
    }

    pub(super) fn choose_computer(&mut self, machine: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        if let Some(source) = self.clone_source(cx) {
            self.source = source.read(cx).value().to_string();
        }
        self.computers = false;
        if self.machine != machine {
            self.machine = machine;
            self.browser = None;
            self._browser_events = None;
            self.form = None;
            cx.emit(ProjectDialogEvent::ClearForms);
        }
        self.set_mode(self.mode, false, window, cx);
    }

    /// Close, Cancel, Esc or a press outside.
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(ProjectDialogEvent::Close);
    }

    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.computers = false;
        cx.emit(ProjectDialogEvent::OpenSettings);
    }

    /// The unreachable computer's fix: reconnect it, or open computer settings.
    pub(super) fn recover(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.machine.clone() else {
            return;
        };
        let action = self
            .server()
            .and_then(|server| crate::machine_view::status_view(&server.status).action);
        if action == Some(crate::machine_view::Action::Retry) {
            if let Err(error) = crate::machines::get().reconnect(&id) {
                eprintln!("nexus-desktop-gpui: reconnect {id}: {error}");
            }
        } else {
            self.open_settings(cx);
        }
        cx.notify();
    }

    /// Add or Clone, or Enter in a field.
    pub(super) fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let clone = self.mode == Mode::Clone;
        if self.busy(cx)
            || self
                .server_clone(cx)
                .is_some_and(|server_clone| clone && server_clone.uncertain)
            || !self.target_ready(clone)
        {
            return;
        }
        cx.emit(match (self.machine.is_some(), self.mode) {
            (remote, Mode::Clone) => ProjectDialogEvent::StartClone { remote },
            (_, Mode::Folder) => ProjectDialogEvent::AddFolder,
        });
    }

    /// The window is adding the folder field's folder (`adding`), or it ended (`problem`: why it failed).
    pub(in crate::workspace) fn set_adding(
        &mut self,
        adding: bool,
        problem: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.adding = adding;
        if let Some(browser) = &self.browser {
            browser.update(cx, |browser, cx| {
                browser.adding = adding;
                if adding || problem.is_some() {
                    browser.problem = problem;
                }
                cx.notify();
            });
        }
        cx.notify();
    }

    /// This computer only: Choose… puts a folder picked with the system's picker in Clone into.
    pub(super) fn choose_clone_parent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        if let Some(form) = self.here_form() {
            form.update(cx, |form, cx| form.choose_parent(window, cx));
        }
    }

    /// This computer only: picks a folder with the system's picker and puts it in the folder field.
    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browser.clone().filter(|_| self.machine.is_none() && !self.adding) else {
            return;
        };
        let picked = pick_project_folder(cx);
        cx.spawn_in(window, async move |_, cx| match picked.await {
            Ok(Some(path)) => {
                if browser
                    .update_in(cx, |browser, window, cx| {
                        browser.set_path(path.to_string_lossy().into_owned(), window, cx)
                    })
                    .is_err()
                {
                    eprintln!("nexus-desktop-gpui: Add a project: The dialog closed while the folder picker was open.");
                }
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("nexus-desktop-gpui: Add a project: {error}");
                browser
                    .update_in(cx, |browser, _, cx| {
                        browser.problem = Some(crate::machine_view::plain_error(&error).into());
                        cx.notify();
                    })
                    .ok();
            }
        })
        .detach();
    }

    /// Whether the body shows the computer's fix: it is unreachable and has one, or it cannot clone yet.
    pub(super) fn recover_shown(&self) -> bool {
        self.server().is_some_and(|server| {
            (!matches!(server.status, Status::Connected { .. })
                && crate::machine_view::status_view(&server.status).action.is_some())
                || (self.mode == Mode::Clone
                    && matches!(server.status, Status::Connected { .. })
                    && !crate::machines::clones(&server.status))
        })
    }
}
