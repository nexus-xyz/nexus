//! Starting a Code session: the where line under a new chat's composer, with Desktop's own chips and menu rows
//! (`nexus-desktop-new-session`). The person picks a project, and the first message starts a session in it, on a cloud
//! machine of its own. With no project, that message starts a chat, until the server offers to start a session there
//! too (`Feature::NoProject`). No server does yet.
//!
//! The model, the effort and the mode are the composer's picker's (`cloud/settings.rs`). The server fills in what the
//! person did not pick, as it does for every app.

use std::cell::Cell;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_new_session::chips::CLOUD_HINT;
use nexus_desktop_new_session::host::LaunchMenuHost;
use nexus_desktop_new_session::menu_side::{self, MenuSide};
use nexus_desktop_new_session::menus::LaunchMenu;
use nexus_desktop_new_session::place::RunPlace;
use nexus_desktop_new_session::project_row::{Badge, Label, pick_row, section_label};
use nexus_desktop_new_session::where_line::{WhereLook, render_where_line};
use nexus_desktop_ui::buttons::{focusable, glyph};
use nexus_desktop_ui::composer_strip::StripTier;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{menu_box, menu_label, menu_row_tagged};
use nexus_desktop_ui::palette::Palette;
use nexus_protocol::hello::Feature;
use nexus_protocol::rows::Project;

use crate::app::NexusWeb;

/// The project menu's width, as Desktop's, in a window with the room.
const MENU: f32 = 480.;

/// What the person picks for the next new session. It stays from one to the next, as on Desktop.
pub struct Start {
    pub(crate) project: Option<String>,
    side: MenuSide,
    /// The server has offered Code sessions. That stays through a reconnect.
    offered: bool,
    /// The server starts them without a project too. That stays as well.
    no_project: bool,
    /// The most width a menu has in this window.
    room: Cell<f32>,
}

impl Default for Start {
    fn default() -> Self {
        Start {
            project: None,
            side: MenuSide::default(),
            offered: false,
            no_project: false,
            room: Cell::new(MENU),
        }
    }
}

impl NexusWeb {
    /// Notes whether the server starts Code sessions.
    pub(crate) fn follow_start(&mut self, cx: &App) {
        if let Some(hello) = self.cloud.read(cx).hello() {
            self.start.offered = hello.features.contains(&Feature::Sessions);
            self.start.no_project = self.start.offered && hello.features.contains(&Feature::NoProject);
        }
    }

    /// Whether the person can start a Code session here.
    pub(crate) fn starts_code(&self, cx: &App) -> bool {
        self.start.offered && !self.is_preview() && !self.cloud.read(cx).projects(cx).is_empty()
    }

    /// Whether the next message starts a Code session, in a project or without one.
    pub(crate) fn starts_session(&self, cx: &App) -> bool {
        let new = self.open().id.is_none() && !self.is_preview();
        (new && self.start.no_project) || self.start_project(cx).is_some()
    }

    /// The project the open new chat starts in. None: it has none, or it started already.
    pub(crate) fn start_project<'a>(&self, cx: &'a App) -> Option<&'a Project> {
        if self.open().id.is_some() || !self.starts_code(cx) {
            return None;
        }
        let picked = self.start.project.as_ref()?;
        self.cloud
            .read(cx)
            .projects(cx)
            .iter()
            .find(|project| project.id == *picked)
    }

    /// The project a message from the composer starts a session in, empty when it starts without one. None: it starts a
    /// chat. A page that has loaded again can send before the server tells the projects: the message still goes to the
    /// one the person picked.
    pub(crate) fn start_id(&self, cx: &App) -> Option<String> {
        if let Some(project) = self.start_project(cx) {
            return Some(project.id.clone());
        }
        let waits = self.open().id.is_none() && !self.is_preview() && !self.cloud.read(cx).knows_projects(cx);
        let picked = self.start.project.clone().filter(|_| waits);
        picked.or_else(|| self.starts_session(cx).then(String::new))
    }

    /// A new session in `project`, from its "+" in the sidebar.
    pub(crate) fn start_in(&mut self, project: String, window: &mut Window, cx: &mut Context<Self>) {
        self.start.project = Some(project);
        self.new_chat(window, cx);
    }

    fn pick_project(&mut self, project: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.start.project = project;
        self.offer_models(cx);
        self.paste_note = None;
        self.close_launch_menu(cx);
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// What the next session works on and where it runs, at the width of `tier`. None: this server starts chats only.
    pub(crate) fn render_where(
        &self,
        tier: StripTier,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.starts_code(cx) && !self.starts_session(cx) {
            return None;
        }
        let room = f32::from(window.viewport_size().width) - 2. * menu_side::MARGIN;
        self.start.room.set(room);
        let project = self.start_project(cx).map(|project| project.name.clone());
        let look = WhereLook {
            plain: project.is_none(),
            // A chat has no machine to name.
            machine: self.starts_session(cx).then_some(RunPlace::Cloud),
            project: project.map_or_else(|| tr("No project"), SharedString::from),
            short_project: tier.short_project,
            project_by_tab: true,
            project_mark: None,
            section: None,
            default_label: None,
            machine_icon_only: tier.where_icons,
            control_reason: None,
            workspace: None,
            measure: None,
            frosted: false,
        };
        Some(render_where_line(self, look, palette, cx))
    }

    fn render_project_menu(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let picked = self.start_project(cx).map(|project| project.id.clone());
        let none = pick_row(
            "launch-no-project",
            Lucide::MessageSquare,
            tr("No project").into(),
            Some(tr("A session, in General").into()),
            Badge::None,
            picked.is_none(),
            palette,
        )
        .debug_selector(|| "launch-no-project".into())
        .on_click(cx.listener(|this, _, window, cx| this.pick_project(None, window, cx)));
        let projects: Vec<Project> = self.cloud.read(cx).projects(cx).to_vec();
        let rows = projects.into_iter().map(|project| {
            let selector = format!("launch-opens-{}", project.id);
            let is = picked.as_ref() == Some(&project.id);
            let row = pick_row(
                SharedString::from(selector.clone()),
                Lucide::Folder,
                Label::from(project.name),
                None,
                Badge::None,
                is,
                palette,
            )
            .debug_selector(move || selector)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.pick_project(Some(project.id.clone()), window, cx);
            }));
            focusable(row, palette)
        });
        let rows: Vec<_> = rows.collect();
        self.launch_box("launch-project-menu", MENU, palette, cx)
            .child(focusable(none, palette))
            .child(section_label(tr("Projects"), None, palette))
            .children(rows)
            .into_any_element()
    }

    /// The browser starts sessions on a new cloud machine only, so this says what that is.
    fn render_machine_menu(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let place = RunPlace::Cloud;
        let cloud = menu_row_tagged(
            "launch-machine-cloud",
            place.name(),
            None,
            Some(tr(CLOUD_HINT)),
            true,
            Some(glyph(place.icon(), palette.icon).size(px(14.)).into_any_element()),
            palette,
        )
        .on_click(cx.listener(|this, _, _, cx| this.close_launch_menu(cx)));
        self.launch_box("launch-machine-menu", 256., palette, cx)
            .child(menu_label(tr("Runs on"), palette))
            .child(focusable(cloud, palette))
            .into_any_element()
    }
}

impl LaunchMenuHost for NexusWeb {
    fn launch_box(&self, id: &'static str, width: f32, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        menu_box(id, width.min(self.start.room.get()), palette)
            .debug_selector(move || id.into())
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_launch_menu(cx)))
    }

    fn close_launch_menu(&mut self, cx: &mut Context<Self>) {
        self.shell.launch = None;
        cx.notify();
    }

    fn launch_menu(&self) -> Option<LaunchMenu> {
        self.shell.launch
    }

    fn toggle_launch_menu(&mut self, menu: LaunchMenu, _: &mut Window, cx: &mut Context<Self>) {
        self.shell.launch = (self.shell.launch != Some(menu)).then_some(menu);
        cx.notify();
    }

    fn menu_side(&self) -> &MenuSide {
        &self.start.side
    }

    fn launch_menu_body(&self, menu: LaunchMenu, _: bool, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        match menu {
            LaunchMenu::Project => self.render_project_menu(palette, cx),
            LaunchMenu::Machine => self.render_machine_menu(palette, cx),
            _ => div().into_any_element(),
        }
    }
}
