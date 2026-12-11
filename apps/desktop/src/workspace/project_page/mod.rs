//! The project page (design `pag_tDBaexRkQGdx`, board P-PAGE): one page in the main area with the project's name, its
//! repositories, three tabs (Members, Setup, Secrets) and a close button. Esc or the X closes it, and the session that
//! was open shows again. Each tab loads when first opened (`models/project_parts.rs`) and keeps what it read until
//! the account changes; the writes wait for the Gateway (`models/project_part_writes.rs`).
//!
//! Local mode shows the same page with every write off and the unavailable line: Members lists the organization's
//! people and teams, read-only; Setup and Secrets show only the reason. It reads no project route.
//!
//! The page holds only what it shows (its tab, menus, dialog and fields); the parts are the projects model's.

mod dialogs;
mod instructions;
mod members;
mod secrets;
mod setup;
mod view;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

use crate::models::project_create::{Candidate, MemberPick, MemberRole};
use crate::models::project_parts::Which;
use crate::models::project_parts_parse::{MemberRow, secret_name_ok};
use crate::models::project_repo_base::{shown_base, typed_base};
use crate::models::project_store::{Kind, ProjectSummary, RepoRef, Role};
use crate::models::projects_mode::ProjectsMode;

/// A tab of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Members,
    Setup,
    Secrets,
    Instructions,
}

impl Tab {
    fn which(self) -> Which {
        match self {
            Tab::Members => Which::Members,
            Tab::Setup => Which::Setup,
            Tab::Secrets => Which::Secrets,
            Tab::Instructions => Which::Instructions,
        }
    }
}

/// What the page asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PageEvent {
    Closed,
    /// A new session in the project (`row`, the sidebar's id), with `prompt` in its composer.
    Session {
        row: String,
        prompt: String,
    },
}

/// Which project the page is for.
#[derive(Clone, Debug)]
pub(super) enum Target {
    /// A Gateway project, by id.
    Gateway { id: String },
    /// Local mode: a project on this computer, with its folder and the unavailable line.
    Local {
        name: String,
        folder: Option<SharedString>,
        line: SharedString,
    },
}

/// A menu open on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    /// A member row's role menu, by `project_part_writes::row_key`.
    Role(String),
    /// A secret row's ⋯ menu, by name.
    Secret(String),
}

/// A dialog open over the page.
pub(super) enum Dialog {
    AddSecret {
        name: Entity<InputState>,
        value: Entity<InputState>,
    },
    Replace {
        name: String,
        value: Entity<InputState>,
    },
    DeleteSecret(String),
    Remove {
        row: MemberRow,
        name: String,
    },
    /// A repository's base branch: the branch a cloud machine clones it at.
    Base {
        repo: RepoRef,
        branch: Entity<InputState>,
    },
}

/// Add people's picker: its search, the picks and their role.
pub(super) struct Picker {
    pub search: Entity<InputState>,
    pub picked: Vec<Candidate>,
    pub role: MemberRole,
}

pub(super) struct ProjectPage {
    /// The sidebar row's id: a Gateway project's group key, or a local project's id.
    pub row: String,
    pub target: Target,
    pub tab: Tab,
    /// The organization's name as the person reads it.
    pub org: String,
    /// The person's id: their row says "you".
    pub person: Option<String>,
    pub mode: Entity<ProjectsMode>,
    pub menu: Option<Menu>,
    pub picker: Option<Picker>,
    pub dialog: Option<Dialog>,
    /// Setup's script, being edited.
    pub editor: Option<Entity<TextareaState>>,
    /// The project's instructions, being edited.
    pub instructions_editor: Option<Entity<TextareaState>>,
    /// What the main area showed when the page opened: another view closes it.
    pub(super) under: u64,
    /// When the open dialog opened: its fade counts from here.
    pub(super) dialog_opened: std::time::Instant,
    pub focus: FocusHandle,
    restore: Option<FocusHandle>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ProjectPage {}

impl Focusable for ProjectPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProjectPage {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        row: String,
        target: Target,
        tab: Tab,
        org: String,
        person: Option<String>,
        mode: Entity<ProjectsMode>,
        under: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let restore = window.focused(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let subscriptions = vec![cx.observe(&mode, |_, _, cx| cx.notify())];
        let mut page = Self {
            row,
            target,
            tab,
            org,
            person,
            mode,
            menu: None,
            picker: None,
            dialog: None,
            editor: None,
            instructions_editor: None,
            under,
            dialog_opened: cx.background_executor().now(),
            focus,
            restore,
            _subscriptions: subscriptions,
        };
        page.open_tab(tab, cx);
        page
    }

    /// The Gateway project's id; None in Local mode.
    pub fn gateway_id(&self) -> Option<&str> {
        match &self.target {
            Target::Gateway { id } => Some(id),
            Target::Local { .. } => None,
        }
    }

    /// The Gateway project as the list has it.
    pub fn project(&self, cx: &App) -> Option<ProjectSummary> {
        let id = self.gateway_id()?;
        self.mode
            .read(cx)
            .gateway_projects()?
            .projects
            .iter()
            .find(|project| project.id == id)
            .cloned()
    }

    /// The name the page shows.
    pub fn name(&self, cx: &App) -> String {
        match &self.target {
            Target::Local { name, .. } => name.clone(),
            Target::Gateway { id } => self
                .project(cx)
                .map(|project| self.mode.read(cx).name_of(&project))
                .unwrap_or_else(|| id.clone()),
        }
    }

    /// The person administers this project, as the Gateway said, until a write came back 403.
    pub fn admin(&self, cx: &App) -> bool {
        let Some(project) = self.project(cx) else {
            return false;
        };
        let demoted = self
            .mode
            .read(cx)
            .page(&project.id)
            .is_some_and(|page| page.writes.demoted);
        project.role == Role::Admin && !demoted
    }

    pub fn personal(&self, cx: &App) -> bool {
        self.project(cx).is_some_and(|project| project.kind == Kind::Personal)
    }

    /// Show `tab`, and read its part if it was never read.
    pub fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.menu = None;
        self.picker = None;
        let personal = self.personal(cx);
        let id = self.gateway_id().map(str::to_string);
        self.mode.update(cx, |mode, cx| {
            // Names for members and for who changed a secret or a version; Local mode lists them.
            mode.load_people(cx);
            let Some(id) = id else {
                return;
            };
            let read = mode.page(&id).is_some_and(|page| match tab {
                Tab::Members => page.members.value.is_some(),
                Tab::Secrets => page.secrets.value.is_some(),
                Tab::Setup => page.setup.value.is_some(),
                Tab::Instructions => page.instructions.value.is_some(),
            });
            // A personal project has no member rows to read.
            if !read && !(tab == Tab::Members && personal) {
                mode.load_part(&id, tab.which(), cx);
            }
            if tab == Tab::Secrets {
                mode.load_org_secrets(cx);
            }
        });
        cx.notify();
    }

    /// Read the open tab again (Retry).
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.gateway_id().map(str::to_string) {
            let which = self.tab.which();
            self.mode.update(cx, |mode, cx| mode.load_part(&id, which, cx));
        }
    }

    /// Esc: a menu, a picker, a dialog or the editor closes first; then the page.
    pub fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() || self.picker.take().is_some() {
        } else if self.dialog.is_some() {
            self.close_dialog(cx);
        } else if self.editor.take().is_some() || self.instructions_editor.take().is_some() {
        } else {
            self.close(window, cx);
            return;
        }
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(restore) = self.restore.take() {
            restore.focus(window, cx);
        }
        cx.emit(PageEvent::Closed);
    }

    pub fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = if self.menu.as_ref() == Some(&menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    // Members.

    pub fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.is_some() {
            self.picker = None;
            cx.notify();
            return;
        }
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(format!("Search {}'s people and teams", self.org)));
        self._subscriptions
            .push(cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
        search.update(cx, |state, cx| state.focus(window, cx));
        self.picker = Some(Picker {
            search,
            picked: Vec::new(),
            role: MemberRole::Member,
        });
        cx.notify();
    }

    pub fn toggle_pick(&mut self, who: Candidate, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            match picker.picked.iter().position(|picked| picked.id == who.id) {
                Some(at) => {
                    picker.picked.remove(at);
                }
                None => picker.picked.push(who),
            }
            cx.notify();
        }
    }

    pub fn set_pick_role(&mut self, role: MemberRole, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.role = role;
            cx.notify();
        }
    }

    /// Add the picks, each its own call (`ProjectsMode::add_members`).
    pub fn add_picked(&mut self, cx: &mut Context<Self>) {
        let (Some(picker), Some(id)) = (self.picker.take(), self.gateway_id().map(str::to_string)) else {
            return;
        };
        let picks = picker
            .picked
            .into_iter()
            .map(|who| MemberPick { who, role: picker.role })
            .collect();
        let (name, org) = (self.name(cx), self.org.clone());
        self.mode
            .update(cx, |mode, cx| mode.add_members(&id, &name, &org, picks, cx));
    }

    pub fn retry_adds(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.gateway_id().map(str::to_string) else {
            return;
        };
        let (name, org) = (self.name(cx), self.org.clone());
        self.mode.update(cx, |mode, cx| mode.retry_adds(&id, &name, &org, cx));
    }

    pub fn dismiss_adds(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.gateway_id().map(str::to_string) {
            self.mode.update(cx, |mode, cx| {
                mode.dismiss_adds(&id);
                cx.notify();
            });
        }
    }

    /// Change `row`'s role, or remove them (`None`, after the confirm).
    pub fn change_member(&mut self, row: MemberRow, role: Option<MemberRole>, name: String, cx: &mut Context<Self>) {
        self.menu = None;
        self.dialog = None;
        let Some(id) = self.gateway_id().map(str::to_string) else {
            return;
        };
        let project = self.name(cx);
        self.mode
            .update(cx, |mode, cx| mode.change_member(&id, &project, &row, role, &name, cx));
    }

    // Secrets.

    pub fn add_secret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("SENTRY_DSN"));
        let value = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Paste the value"));
        self.watch_field(&name, cx);
        self.watch_field(&value, cx);
        name.update(cx, |state, cx| state.focus(window, cx));
        self.open_dialog(Dialog::AddSecret { name, value }, cx);
    }

    pub fn replace_secret(&mut self, secret: String, window: &mut Window, cx: &mut Context<Self>) {
        let value = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Paste the new value")
        });
        self.watch_field(&value, cx);
        value.update(cx, |state, cx| state.focus(window, cx));
        self.open_dialog(Dialog::Replace { name: secret, value }, cx);
    }

    pub fn open_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.menu = None;
        if let Some(id) = self.gateway_id().map(str::to_string) {
            self.mode.update(cx, |mode, _| mode.clear_secret_save(&id));
        }
        self.dialog = Some(dialog);
        self.dialog_opened = cx.background_executor().now();
        cx.notify();
    }

    fn watch_field(&mut self, field: &Entity<InputState>, cx: &mut Context<Self>) {
        self._subscriptions
            .push(cx.subscribe(field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        if let Some(id) = self.gateway_id().map(str::to_string) {
            self.mode.update(cx, |mode, _| {
                mode.clear_secret_save(&id);
                mode.clear_base_save(&id);
            });
        }
        cx.notify();
    }

    // Repositories.

    /// The base branch dialog for `repo`, its field holding the base it shows now.
    pub fn open_base(&mut self, repo: RepoRef, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self
            .gateway_id()
            .and_then(|id| self.mode.read(cx).page(id))
            .map(|page| page.writes.bases.clone())
            .unwrap_or_default();
        let current = shown_base(&repo, &saved).unwrap_or_default();
        let branch = cx.new(|cx| InputState::new(window, cx).placeholder("The default branch"));
        branch.update(cx, |state, cx| {
            state.set_value(current, window, cx);
            state.focus(window, cx);
        });
        self.watch_field(&branch, cx);
        if let Some(id) = self.gateway_id().map(str::to_string) {
            self.mode.update(cx, |mode, _| mode.clear_base_save(&id));
        }
        self.open_dialog(Dialog::Base { repo, branch }, cx);
    }

    /// Save the dialog's base: the typed branch, or the default branch for an empty field.
    pub fn save_base(&mut self, cx: &mut Context<Self>) {
        let (Some(Dialog::Base { repo, branch }), Some(id)) = (&self.dialog, self.gateway_id().map(str::to_string))
        else {
            return;
        };
        let Ok(base) = typed_base(&branch.read(cx).value()) else {
            return;
        };
        let (repo, project) = (repo.clone(), self.name(cx));
        self.mode
            .update(cx, |mode, cx| mode.set_repo_base(&id, &project, &repo, base, cx));
    }

    /// The secret dialog's name and value, when Save may send them.
    pub fn secret_draft(&self, cx: &App) -> Option<(String, String)> {
        let (name, value) = match self.dialog.as_ref()? {
            Dialog::AddSecret { name, value } => (name.read(cx).value().trim().to_string(), value),
            Dialog::Replace { name, value } => (name.clone(), value),
            _ => return None,
        };
        let value = value.read(cx).value().to_string();
        (secret_name_ok(&name) && !value.is_empty()).then_some((name, value))
    }

    /// Save the dialog's secret. The value field is cleared at once: the value lives only in the call.
    pub fn save_secret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((name, value)), Some(id)) = (self.secret_draft(cx), self.gateway_id().map(str::to_string)) else {
            return;
        };
        if !self.mode.read(cx).writes_on() {
            return;
        }
        if let Some(Dialog::AddSecret { value: field, .. } | Dialog::Replace { value: field, .. }) = &self.dialog {
            field.update(cx, |state, cx| state.set_value("", window, cx));
        }
        let project = self.name(cx);
        self.mode
            .update(cx, |mode, cx| mode.save_secret(&id, &project, &name, value, cx));
    }

    pub fn delete_secret(&mut self, secret: String, cx: &mut Context<Self>) {
        self.dialog = None;
        let Some(id) = self.gateway_id().map(str::to_string) else {
            return;
        };
        let project = self.name(cx);
        self.mode
            .update(cx, |mode, cx| mode.delete_secret(&id, &project, &secret, cx));
    }

    // Setup.

    pub fn edit_setup(&mut self, script: String, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 24).submit_on_enter(false));
        editor.update(cx, |state, cx| {
            state.set_value(script, window, cx);
            state.focus(window, cx);
        });
        self.editor = Some(editor);
        cx.notify();
    }

    /// Save the editor's script as the next version (`Some`), or check the current one again.
    pub fn save_setup(&mut self, script: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = self.gateway_id().map(str::to_string) else {
            return;
        };
        if script.is_some() {
            self.editor = None;
        }
        let project = self.name(cx);
        self.mode
            .update(cx, |mode, cx| mode.save_setup(&id, &project, script, cx));
        cx.notify();
    }

    /// A session in the project with `prompt`: Propose a change, Fix it in a session.
    pub fn session(&mut self, prompt: String, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        // The window closes the page as it opens the session.
        cx.emit(PageEvent::Session {
            row: self.row.clone(),
            prompt,
        });
    }
}
