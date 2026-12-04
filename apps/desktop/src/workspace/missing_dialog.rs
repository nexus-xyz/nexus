//! "<repo> isn't on this computer": a repository picked to run where it has no copy. The choice blocks
//! the screen, so it is a dialog and not a card above the composer: clone it there (the default, Enter), or run the
//! session in the cloud, where nothing downloads. Clone is the dialog's second step, with the repository fixed and
//! only the folder to pick. The dialog's own view (`missing_view.rs`) owns the repository and draws both steps; the
//! window opens the clone form (`clones.rs`) and hands it to the view.

use crate::cloud::CloudRepo;
use crate::workspace::glass::FloatingGround;
use crate::workspace::overlay::OverlaySlot;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cloud_view::CloudUi;
use super::missing_view::{MissingDialog, MissingEvent, MissingForm};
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
        let events = cx.subscribe_in(&view, window, |this, _, event: &MissingEvent, window, cx| match event {
            MissingEvent::Clone => this.missing_clone(window, cx),
            MissingEvent::Back => this.missing_back(cx),
            MissingEvent::Cloud => this.pick_cloud(window, cx),
            MissingEvent::Cancel => this.missing_cancel(cx),
        });
        self.cloud_ui.missing = Some(Missing { view, _events: events });
        self.hand_missing_form(cx);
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
        match key.key.as_str() {
            "escape" if step_two => self.missing_back(cx),
            "escape" => self.missing_cancel(cx),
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
