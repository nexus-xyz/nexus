//! "Runs on", the machine chip's menu (design `pag_KuDu8uxRXNPV`): only places. This computer, Cloud (a machine of its
//! own, made when the session starts), the person's servers with their status, the other sessions' running machines,
//! and Add a server. A "Default" tag marks the place the project's default picks. In a Gateway project a footer holds
//! Set default…, which opens the setting itself (Project settings › This computer). The window reads what it shows
//! into a [`MachineMenu`]; a click asks the window to [`NewSessionHost::pick_machine`]. The checked row is the
//! [`RunPlace`] the chip names.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{
    UNAVAILABLE, menu_divider, menu_item_hover, menu_label, menu_row_marked, menu_row_still_marked, menu_row_tagged,
};
use nexus_desktop_ui::palette::Palette;

use crate::chips::{CLOUD_HINT, cloud_closed_note};
use crate::host::NewSessionHost;
use crate::place::RunPlace;

/// What a row of "Runs on" picks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MachinePick {
    /// This computer.
    Here,
    /// A machine of its own in the cloud.
    Cloud,
    /// The server with this id.
    Server(String),
    /// The cloud machine of another session, by its id: the new session gets a worktree of its own there.
    Running(String),
    /// Add a server: Settings › Servers.
    AddServer,
    /// Set default…: the project's settings on This computer, with the focus on where new sessions run.
    SetDefault,
}

/// The place a Gateway project's default picks: its row carries the "Default" tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultPlace {
    Here,
    Cloud,
    /// The server with this id.
    Server(String),
}

/// The footer's Set default….
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SetDefault {
    /// No Gateway project: there is no default to set.
    #[default]
    Hidden,
    /// In a Gateway project, with why its default can't apply now (offline), under the footer.
    Shown { why: Option<SharedString> },
}

/// A server's row: its name, and its status and address as the hint. In a Gateway project the hint says whether the
/// project is set up there (design `pag_CAq2QUD3PExg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRow {
    pub id: String,
    pub name: String,
    pub hint: String,
    /// The Gateway project is not set up there: the row carries "Set up…", and a pick opens its set-up.
    pub set_up: bool,
}

/// A row of "Running machines": the cloud machine of another session, named by that session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningRow {
    pub machine: String,
    pub session: String,
}

/// What "Runs on" shows, as the window reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MachineMenu {
    /// Where the session runs: its row is checked.
    pub place: RunPlace,
    /// The place the project's default picks, tagged "Default". None outside a Gateway project, and while the
    /// default can't apply.
    pub default: Option<DefaultPlace>,
    pub servers: Vec<ServerRow>,
    /// The other sessions' machines that run now and have a checkout to branch from.
    pub running: Vec<RunningRow>,
    /// Why cloud machines are unavailable (`chips::cloud_closed`): Cloud is greyed and inert with this line.
    pub cloud_closed: Option<&'static str>,
    pub set_default: SetDefault,
}

impl MachineMenu {
    /// The tag on the row of `place`, when the project's default picks it.
    fn tag(&self, place: DefaultPlace) -> Option<SharedString> {
        (self.default == Some(place)).then(|| tr("Default"))
    }

    /// A server row's tag: "Default" when the project's default picks it, else "Set up…" while the project is not set
    /// up there.
    pub fn server_tag(&self, server: &ServerRow) -> Option<SharedString> {
        self.tag(DefaultPlace::Server(server.id.clone()))
            .or_else(|| server.set_up.then(|| tr("Set up…")))
    }

    /// Server `id` is checked.
    pub fn server_picked(&self, id: &str) -> bool {
        matches!(&self.place, RunPlace::Server { id: picked, .. } if picked == id)
    }

    /// The running machine `id` is checked.
    pub fn running_picked(&self, id: &str) -> bool {
        matches!(&self.place, RunPlace::Running { machine, .. } if machine == id)
    }
}

/// The hint of another session's machine.
const RUNNING_HINT: &str = "Shares its machine, in a worktree of its own";

/// This computer's hint: when a session there stops.
pub fn here_hint() -> SharedString {
    if cfg!(target_os = "macos") {
        tr("Stops when this Mac sleeps or Nexus quits")
    } else {
        tr("Stops when this computer sleeps or Nexus quits")
    }
}

/// Add a server's hint.
const ADD_SERVER_HINT: &str = "Run sessions on a machine of yours";

/// The menu, in the host's launch box.
pub fn render_machine_menu<H: NewSessionHost>(
    host: &H,
    menu: &MachineMenu,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    let frame = host.launch_box("launch-machine-menu", 256., palette, cx);
    let pick = |pick: MachinePick| {
        cx.listener(move |this: &mut H, _: &ClickEvent, window, cx| this.pick_machine(pick.clone(), window, cx))
    };
    // The keyboard reaches every row: Tab moves, Enter picks. A press leaves the focus where it is.
    let reached = move |row: Stateful<Div>| {
        row.tab_index(0)
            .focus_visible(|style| menu_item_hover(style, palette))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
    };
    let mark = |icon: Lucide| glyph(icon, palette.icon).size(px(14.)).into_any_element();
    let tagged = |id: String, place: RunPlace, tag: Option<SharedString>, hint: SharedString, picked: bool| {
        reached(menu_row_tagged(
            SharedString::from(id.clone()),
            place.name(),
            tag,
            Some(hint),
            picked,
            Some(mark(place.icon())),
            palette,
        ))
        .debug_selector(move || id.clone())
    };
    let row = |id: String, place: RunPlace, hint: SharedString, picked: bool| tagged(id, place, None, hint, picked);
    let servers: Vec<_> = menu
        .servers
        .iter()
        .map(|server| {
            let place = RunPlace::Server {
                id: server.id.clone(),
                name: server.name.clone(),
            };
            tagged(
                format!("launch-machine-{}", server.id),
                place,
                menu.server_tag(server),
                server.hint.clone().into(),
                menu.server_picked(&server.id),
            )
            .on_click(pick(MachinePick::Server(server.id.clone())))
        })
        .collect();
    let running: Vec<_> = menu
        .running
        .iter()
        .map(|running| {
            let place = RunPlace::Running {
                machine: running.machine.clone(),
                session: running.session.clone(),
            };
            row(
                format!("launch-running-{}", running.machine),
                place,
                tr(RUNNING_HINT),
                menu.running_picked(&running.machine),
            )
            .on_click(pick(MachinePick::Running(running.machine.clone())))
        })
        .collect();
    frame
        .child(menu_label(tr("Runs on"), palette))
        .child(
            tagged(
                "launch-machine-here".into(),
                RunPlace::ThisComputer,
                menu.tag(DefaultPlace::Here),
                here_hint(),
                menu.place == RunPlace::ThisComputer,
            )
            .on_click(pick(MachinePick::Here)),
        )
        .child(match menu.cloud_closed {
            // Cloud machines are unavailable: the row stays, muted and inert, with why. No pick, no repository menu.
            Some(reason) => v_flex()
                .child(
                    menu_row_still_marked(
                        "launch-machine-cloud-off",
                        tr("Cloud"),
                        Some(tr(CLOUD_HINT)),
                        mark(Lucide::Cloud),
                        palette,
                    )
                    .debug_selector(|| "launch-machine-cloud-off".into())
                    .opacity(UNAVAILABLE)
                    .cursor_default()
                    .on_click(|_, _, cx| cx.stop_propagation()),
                )
                .child(cloud_closed_note(reason, palette))
                .into_any_element(),
            None => tagged(
                "launch-machine-cloud".into(),
                RunPlace::Cloud,
                menu.tag(DefaultPlace::Cloud),
                tr(CLOUD_HINT),
                menu.place == RunPlace::Cloud,
            )
            .on_click(pick(MachinePick::Cloud))
            .into_any_element(),
        })
        .children(servers)
        .when(!running.is_empty(), |menu| {
            menu.child(div().h(px(8.)))
                .child(menu_label(tr("Running machines"), palette))
                .children(running)
        })
        // An action, not a place: a full row with its plus, in muted text.
        .child(
            reached(menu_row_marked(
                "launch-add-server",
                tr("Add a server…"),
                Some(tr(ADD_SERVER_HINT)),
                false,
                Some(mark(Lucide::Plus)),
                palette,
            ))
            .debug_selector(|| "launch-add-server".into())
            .text_color(palette.muted)
            .on_click(pick(MachinePick::AddServer)),
        )
        .map(|frame| match &menu.set_default {
            SetDefault::Hidden => frame,
            SetDefault::Shown { why } => frame
                .child(menu_divider(palette))
                .child(set_default_button(reached, palette).on_click(pick(MachinePick::SetDefault)))
                .when_some(why.clone(), |frame, why| frame.child(footer_note(why, palette))),
        })
        .into_any_element()
}

/// The footer's one button: it opens the setting, so it is a quiet text button, not a row like the places.
fn set_default_button(reached: impl Fn(Stateful<Div>) -> Stateful<Div>, palette: Palette) -> Stateful<Div> {
    reached(
        h_flex()
            .id("launch-set-default")
            .debug_selector(|| "launch-set-default".into())
            .h(px(28.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(8.))
            .text_size(px(12.5))
            .text_color(palette.muted)
            .cursor_pointer()
            .hover(|style| menu_item_hover(style, palette).text_color(palette.foreground))
            .child(glyph(Lucide::SlidersHorizontal, palette.icon).size(px(14.)))
            .child(tr("Set default…")),
    )
}

/// Why the project's default can't apply now, under the footer.
fn footer_note(why: SharedString, palette: Palette) -> impl IntoElement {
    div()
        .debug_selector(|| "launch-set-default-why".into())
        .px(px(10.))
        .pb(px(6.))
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.muted)
        .child(why)
}

#[cfg(test)]
#[path = "machine_menu_tests.rs"]
mod tests;
