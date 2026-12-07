//! The Code top bar's where-it-runs chip and its Move menu. Each part of the bar's place is its own menu: where the
//! session runs opens Move, the branch opens the git panel ([`super::git_panel`]). The project is not one of them: it is
//! fixed once the session has its first message, so nothing here changes it.
//!
//! Move lists this computer, the person's servers and Cloud, with a check on where the session runs now. Moving a
//! running session to another machine is not built yet: the other rows are drawn still, and one line under them says
//! so, so the menu never offers a move it cannot make.

use crate::workspace::MenuTrigger;
use crate::workspace::overlay::{Overlay, OverlaySlot};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::TopPanel;
use super::git_panel::popover;
use super::title_fit::{MACHINE_MAX, Step};
use crate::code::{CodeSession, THIS_COMPUTER};
use crate::i18n::tr;
use crate::palette::Palette;
use crate::workspace::code_dock::{menu_box, menu_label, menu_row_still};
use crate::workspace::{Workspace, glyph};

/// Where a session runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum RunsOn {
    Here,
    /// One of the person's servers, by id.
    Server(String),
    Cloud,
}

/// A server as the Move menu lists it.
pub(in crate::workspace) struct ServerPlace<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Its status and address: "Connected · build-box".
    pub hint: String,
}

/// One row of the Move menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) struct MoveRow {
    pub key: String,
    pub icon: Lucide,
    pub label: String,
    pub hint: Option<String>,
    /// Where the session runs now: the row has the check.
    pub current: bool,
}

/// The Move menu's rows: this computer, each server, then Cloud, as the new session's "Runs on" menu orders them.
pub(in crate::workspace) fn move_rows(runs_on: &RunsOn, servers: &[ServerPlace]) -> Vec<MoveRow> {
    let here = MoveRow {
        key: "here".into(),
        icon: Lucide::Laptop,
        label: THIS_COMPUTER.into(),
        hint: None,
        current: *runs_on == RunsOn::Here,
    };
    let servers = servers.iter().map(|server| MoveRow {
        key: format!("server-{}", server.id),
        icon: Lucide::Server,
        label: server.name.into(),
        hint: Some(server.hint.clone()),
        current: matches!(runs_on, RunsOn::Server(id) if id == server.id),
    });
    let cloud = MoveRow {
        key: "cloud".into(),
        icon: Lucide::Cloud,
        label: "Cloud".into(),
        hint: None,
        current: *runs_on == RunsOn::Cloud,
    };
    std::iter::once(here)
        .chain(servers)
        .chain(std::iter::once(cloud))
        .collect()
}

impl Workspace {
    /// Where session `session` runs, as the top bar's place has it (`code_place`).
    pub(in crate::workspace) fn runs_on(&self, session: &CodeSession) -> RunsOn {
        match session.machine.as_deref() {
            Some(machine) if self.cloud_machines.iter().any(|candidate| candidate.id == machine) => RunsOn::Cloud,
            Some(machine) if self.servers.iter().any(|server| server.id == machine) => {
                RunsOn::Server(machine.to_string())
            }
            _ => RunsOn::Here,
        }
    }

    fn move_open(&self, id: &str) -> bool {
        matches!(self.overlay.code_top(), Some(TopPanel::Move(open)) if open == id)
    }

    /// Open session `id`'s Move menu, or close it when it is open.
    fn toggle_move_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.move_open(id) {
            self.overlay.close_code_top();
        } else {
            self.open_overlay(Overlay::CodeTop(TopPanel::Move(id.to_string())));
        }
        cx.notify();
    }

    /// The where-it-runs chip, with its Move menu under it. This computer shows its icon alone; a server or the cloud
    /// adds its name until the bar is tight (`title_fit::Step::machine_name`).
    pub(super) fn render_machine_chip(
        &self,
        session: &CodeSession,
        step: Step,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.move_open(&session.id);
        let (icon, name) = self
            .code_place(session)
            .machine
            .map_or((Lucide::Laptop, None), |(icon, name)| (icon, Some(name)));
        let tip: SharedString = tr("Runs on {machine}")
            .replace("{machine}", name.as_deref().unwrap_or(THIS_COMPUTER))
            .into();
        let id = session.id.clone();
        let chip = h_flex()
            .id("code-machine")
            .debug_selector(|| "code-machine".into())
            .flex_none()
            .h(px(28.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(palette.muted)
            .cursor_pointer()
            .when(open, |chip| chip.bg(palette.selected).text_color(palette.foreground))
            .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
            .child(glyph(icon, palette.icon))
            .when_some(name.filter(|_| step.machine_name()), |chip, name| {
                chip.child(div().max_w(px(MACHINE_MAX)).truncate().child(name))
            })
            .when(!open, |chip| {
                chip.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .menu_trigger(
                open,
                cx,
                {
                    let id = id.clone();
                    move |this| this.move_open(&id)
                },
                move |this, _, cx| this.toggle_move_menu(&id, cx),
            );
        div()
            .relative()
            .child(chip)
            .when(open, |frame| frame.child(self.render_move_menu(session, palette, cx)))
            .into_any_element()
    }

    fn render_move_menu(&self, session: &CodeSession, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let servers: Vec<ServerPlace> = self
            .servers
            .iter()
            .map(|server| ServerPlace {
                id: &server.id,
                name: &server.name,
                hint: format!(
                    "{} · {}",
                    crate::machine_view::status_view(&server.status).label,
                    server.ssh
                ),
            })
            .collect();
        let rows = move_rows(&self.runs_on(session), &servers);
        let mut body = menu_box("move-menu", 256., palette)
            .text_size(px(13.))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                if matches!(this.overlay.code_top(), Some(TopPanel::Move(_))) {
                    this.overlay.close_code_top();
                    cx.notify();
                }
            }))
            .child(menu_label("Move", palette));
        for row in rows {
            let current = row.current;
            body = body.child(
                menu_row_still(
                    SharedString::from(format!("move-{}", row.key)),
                    row.label.into(),
                    row.hint.map(SharedString::from),
                    current,
                    palette,
                )
                .when(!current, |row| row.text_color(palette.faint)),
            );
        }
        // Move can only show where the session runs until a session can change machine.
        body = body.child(
            div()
                .px(px(10.))
                .pt(px(4.))
                .pb(px(6.))
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(palette.faint)
                .child(tr(
                    "Moving a session to another machine is not available yet. Start a new session there instead.",
                )),
        );
        popover(body, palette)
    }
}

#[cfg(test)]
mod tests {
    use super::{MoveRow, RunsOn, ServerPlace, move_rows};

    fn servers() -> Vec<ServerPlace<'static>> {
        vec![
            ServerPlace {
                id: "m_box",
                name: "build-box",
                hint: "Connected · build-box".into(),
            },
            ServerPlace {
                id: "m_gpu",
                name: "gpu",
                hint: "Offline · gpu".into(),
            },
        ]
    }

    fn current(rows: &[MoveRow]) -> Vec<&str> {
        rows.iter()
            .filter(|row| row.current)
            .map(|row| row.key.as_str())
            .collect()
    }

    #[test]
    fn move_lists_this_computer_then_the_servers_then_cloud() {
        let rows = move_rows(&RunsOn::Here, &servers());
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["here", "server-m_box", "server-m_gpu", "cloud"]);
        assert_eq!(rows[1].hint.as_deref(), Some("Connected · build-box"));
    }

    #[test]
    fn the_check_is_on_where_it_runs_now_and_only_there() {
        assert_eq!(current(&move_rows(&RunsOn::Here, &servers())), ["here"]);
        assert_eq!(
            current(&move_rows(&RunsOn::Server("m_gpu".into()), &servers())),
            ["server-m_gpu"]
        );
        assert_eq!(current(&move_rows(&RunsOn::Cloud, &servers())), ["cloud"]);
    }

    #[test]
    fn with_no_servers_move_still_offers_this_computer_and_cloud() {
        let rows = move_rows(&RunsOn::Cloud, &[]);
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["here", "cloud"]);
    }
}
