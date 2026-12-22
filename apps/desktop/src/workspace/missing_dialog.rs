//! "<repo> isn't on this computer": a repository picked to run where it has no copy. The choice blocks
//! the screen, so it is a dialog and not a card above the composer: clone it there (the default, Enter), or run the
//! session in the cloud, where nothing downloads. Clone is the dialog's second step, with the repository fixed and
//! only the folder to pick. The dialog's own view (`missing_view.rs`) owns the repository and draws both steps; the
//! window opens the clone form (`clones.rs`) and hands it to the view.
//!
//! For a Gateway project not set up on a server, the dialog sets up the whole project there instead (design
//! `pag_CAq2QUD3PExg`, board N2): clone it there, or use a folder already there.

use crate::cloud::CloudRepo;
use crate::workspace::glass::FloatingGround;
use crate::workspace::overlay::OverlaySlot;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cloud_default::InProject;
use super::cloud_view::CloudUi;
use super::missing_view::{MissingDialog, MissingEvent, MissingForm, SetUpOn};
use super::project_clone_here::CloneHere;
use super::project_clone_server::first_folder_on;
use super::{View, Workspace};
use crate::motion;
use crate::palette::Palette;

/// The open missing-folder dialog: its view, and the window's subscription to its events.
pub(super) struct Missing {
    view: Entity<MissingDialog>,
    _events: Subscription,
}

impl CloudUi {
    /// The repository waiting for a choice, while the dialog is open.
    pub(super) fn missing_repo<'a>(&'a self, cx: &'a App) -> Option<&'a CloudRepo> {
        self.missing.as_ref().map(|missing| missing.view.read(cx).repo())
    }

    /// The server the waiting repository was picked for; None for this computer or with no dialog.
    pub(super) fn missing_on<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        self.missing.as_ref().and_then(|missing| missing.view.read(cx).on())
    }

    /// The dialog's view, while it is open.
    pub(super) fn missing_view(&self) -> Option<&Entity<MissingDialog>> {
        self.missing.as_ref().map(|missing| &missing.view)
    }

    /// Closes the dialog and hands back its repository.
    pub(super) fn take_missing_repo(&mut self, cx: &App) -> Option<CloudRepo> {
        self.missing.take().map(|missing| missing.view.read(cx).repo().clone())
    }
}

impl Workspace {
    /// Opens the dialog for `repo`, missing on server `on` (None: this computer); None closes it.
    pub(super) fn set_missing(
        &mut self,
        repo: Option<CloudRepo>,
        on: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = repo else {
            self.cloud_ui.missing = None;
            return;
        };
        let place = self.missing_place(on.as_deref());
        let view = cx.new(|_| MissingDialog::new(repo, on, place.into()));
        self.show_missing(view, window, cx);
        self.hand_missing_form(cx);
    }

    /// Opens the dialog for Gateway project `project`, not set up on server `server` (design `pag_CAq2QUD3PExg`,
    /// board N2). False for a project with no repository: there is nothing to clone.
    pub(super) fn set_project_missing(
        &mut self,
        project: &InProject,
        server: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(repo) = project.repo.clone() else {
            return false;
        };
        let place = self.missing_place(Some(server));
        let set_up = SetUpOn {
            project: project.id.clone(),
            name: project.name.clone(),
            repos: project.keys.len(),
            clone_to: first_folder_on(&place, &project.name),
        };
        let view = cx.new(|_| MissingDialog::new(repo, Some(server.to_string()), place.into()).setting_up(set_up));
        self.show_missing(view, window, cx);
        true
    }

    fn show_missing(&mut self, view: Entity<MissingDialog>, window: &mut Window, cx: &mut Context<Self>) {
        let events = cx.subscribe_in(&view, window, |this, _, event: &MissingEvent, window, cx| match event {
            MissingEvent::Clone => this.missing_clone(window, cx),
            MissingEvent::Back => this.missing_back(cx),
            MissingEvent::Cloud => this.pick_cloud(window, cx),
            MissingEvent::Cancel => this.missing_cancel(cx),
            MissingEvent::SetUp => this.missing_set_up(window, cx),
            MissingEvent::Choose => this.missing_choose(window, cx),
        });
        self.cloud_ui.missing = Some(Missing { view, _events: events });
    }

    /// The project and server of the open N2 dialog.
    fn missing_set_up_on(&self, cx: &App) -> Option<(String, String)> {
        let view = self.cloud_ui.missing_view()?.read(cx);
        Some((view.set_up_on()?.project.clone(), view.on()?.to_string()))
    }

    /// Clone it on the server: the project's set-up dialog there, and the message waits for it.
    fn missing_set_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((project, server)) = self.missing_set_up_on(cx) else {
            return;
        };
        self.cloud_ui.missing = None;
        CloneHere::open_on_server(self, &project, &server, true, window, cx);
        cx.notify();
    }

    /// Use a folder already on the server: Project settings › Servers, on that server, picking a folder. The draft stays
    /// in the composer.
    fn missing_choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((project, server)) = self.missing_set_up_on(cx) else {
            return;
        };
        self.cloud_ui.missing = None;
        let name = self.missing_place(Some(&server));
        let row = format!("{}{project}", super::gateway_groups::GATEWAY_KEY);
        self.open_project_page(&row, super::project_page::Tab::Servers, window, cx);
        if let Some(page) = self.org_scope.project_ui.page().cloned() {
            page.update(cx, |page, cx| page.choose_folder_on(server, name, window, cx));
        }
        cx.notify();
    }

    /// Hands the dialog the clone form open in New session's project menu for its place, if any: the second step
    /// shows it until the window closes it.
    fn hand_missing_form(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.cloud_ui.missing_view().cloned() else {
            return;
        };
        let form = match self.cloud_ui.missing_on(cx).map(String::from) {
            Some(server) => self
                .server_folder_for(&server, true, cx)
                .map(|folder| MissingForm::Server(folder.downgrade())),
            None => self.menu_clone(cx).map(|form| MissingForm::Here(form.downgrade())),
        };
        view.update(cx, |view, cx| view.set_form(form, cx));
    }

    /// The dialog shows while a repository waits for a choice on the new session's screen.
    fn missing_open(&self) -> bool {
        matches!(self.view, View::NewCode) && !self.cloud_ui.on && self.cloud_ui.missing.is_some()
    }

    /// Where the repository is missing: this computer, or the server it was picked for.
    fn missing_place(&self, on: Option<&str>) -> String {
        on.and_then(|id| self.servers.iter().find(|server| server.id == id))
            .map_or_else(|| "this computer".to_string(), |server| server.name.to_string())
    }

    /// Whether the dialog shows its second step, the clone form.
    fn missing_step_two(&self, cx: &App) -> bool {
        self.cloud_ui
            .missing_view()
            .is_some_and(|view| view.read(cx).step_two(cx))
    }

    /// Clone to <place>: the dialog's second step.
    fn missing_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.cloud_ui.missing_repo(cx).cloned() else {
            return;
        };
        let on = self.cloud_ui.missing_on(cx).map(String::from);
        self.clone_here(repo.url, repo.name, on, window, cx);
        self.hand_missing_form(cx);
        self.overlay.close_launch_menu();
        cx.notify();
    }

    /// Back to the two choices. A clone that runs keeps its form.
    fn missing_back(&mut self, cx: &mut Context<Self>) {
        if self.cloud_ui.missing_on(cx).is_some() {
            self.drop_idle_menu_server_folder(cx);
        } else {
            self.drop_idle_menu_clone(cx);
        }
        // A form made in this same update lives on until the update ends: the dialog reads the slot again now.
        self.hand_missing_form(cx);
        cx.notify();
    }

    /// Cancel: no repository picked, and the session stays where it was asked to run.
    fn missing_cancel(&mut self, cx: &mut Context<Self>) {
        if self.clones.window_cloning(cx) || self.clones.server_cloning(cx) {
            return;
        }
        self.missing_back(cx);
        self.cloud_ui.missing = None;
        cx.notify();
    }

    /// Esc steps back, then cancels; Enter on the first step clones. Every other key stays out of the composer under
    /// the dialog. Answers whether the key was the dialog's.
    pub(super) fn missing_dialog_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.missing_open() {
            return false;
        }
        let step_two = self.missing_step_two(cx);
        let set_up = self.missing_set_up_on(cx).is_some();
        match key.key.as_str() {
            "escape" if step_two => self.missing_back(cx),
            "escape" => self.missing_cancel(cx),
            "enter" if set_up => self.missing_set_up(window, cx),
            "enter" if !step_two => self.missing_clone(window, cx),
            // The clone form's fields take their own keys.
            _ if step_two => return false,
            _ => {}
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn render_missing_dialog(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.missing_open() {
            return None;
        }
        let missing = self.cloud_ui.missing.as_ref()?;
        // Opens over 200ms: the screen dims, and the dialog fades in as it rises 6px (`motion::UI_LONG`). The view
        // fades a new step in.
        let dialog = v_flex()
            .id("missing-dialog")
            .occlude()
            .w(px(440.))
            .p(px(16.))
            .rounded(px(16.))
            .floating_ground(16., palette.menu, true, &palette)
            .border_1()
            .border_color(palette.menu_ring())
            .shadow(palette.pop_drop())
            .text_color(palette.foreground)
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(missing.view.clone());
        let reduce = cx.reduce_motion();
        Some(
            deferred(
                div()
                    .id("missing-overlay")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(palette.scrim)
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.missing_cancel(cx)))
                    .child(dialog.with_animation(
                        "missing-in",
                        Animation::new(motion::UI_LONG).with_easing(motion::ease_out),
                        move |dialog, delta| {
                            let rise = if reduce { 0. } else { 6. * (1. - delta) };
                            dialog.opacity(delta).mt(px(rise))
                        },
                    ))
                    .with_animation(
                        "missing-scrim-in",
                        Animation::new(motion::UI_LONG).with_easing(motion::ease_out),
                        |overlay, delta| overlay.opacity(delta),
                    ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
