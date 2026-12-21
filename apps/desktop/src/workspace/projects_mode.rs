//! The project cloud parts that the projects mode (`models/projects_mode.rs`) decides: the project menu's Members,
//! Setup and Secrets, which open the project page (`project_page/`), and the row's setup status chip. In Local mode the
//! chip shows nothing, and the menu rows open the page with every write off.
//!
//! The menu and the chip take the row's [`CloudLink`] (`Workspace::project_link`, `org_scope.rs`): `None` draws
//! nothing.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::project_page::Tab;
use crate::gateway::Account;
use crate::models::project_parts_parse::{Setup, SetupFailure};
use crate::models::project_store::SetupStatus;
use crate::models::projects_mode::{Mode, unavailable_line};
use crate::palette::Palette;
use crate::ui::tooltip::Tip as _;

pub(super) use crate::ui::menu::UNAVAILABLE;

/// How the project cloud parts are drawn while an account is on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cloud {
    /// Gateway mode: drawn enabled.
    Available,
    /// Local mode: drawn greyed, with this one quiet line.
    Unavailable(SharedString),
}

impl Cloud {
    /// The parts for `account` in `mode`: none without an account, whose organization they belong to, except in
    /// Gateway mode before the account is read (offline): its saved projects' parts.
    pub(super) fn of(account: Option<&Account>, mode: Mode) -> Option<Self> {
        if mode.gateway() {
            return Some(Cloud::Available);
        }
        let account = account?;
        let org = if account.org_name.is_empty() {
            &account.org
        } else {
            &account.org_name
        };
        Some(Cloud::Unavailable(unavailable_line(org).into()))
    }

    /// The one quiet line while the parts are unavailable.
    pub(super) fn unavailable(&self) -> Option<SharedString> {
        match self {
            Cloud::Available => None,
            Cloud::Unavailable(line) => Some(line.clone()),
        }
    }
}

/// What a project row's cloud parts need (`Workspace::project_link`, `org_scope.rs`): how they are drawn, the
/// chip's setup answer, and what opens the project page on a tab. None for a row with nothing to open: no account in
/// Local mode, or, in Gateway mode, a folder in no Gateway project.
#[derive(Clone)]
pub(super) struct CloudLink {
    pub cloud: Cloud,
    /// Gateway mode: the project's last setup answer, once read.
    pub setup: Option<Setup>,
    /// The row's id, for the chip's element id.
    pub row: String,
    pub open: Rc<dyn Fn(Tab, &mut Window, &mut App)>,
    /// Opens Settings › Cloud at its GitHub step: the chip's click when Nexus's GitHub connection failed the check.
    pub connect_github: Rc<dyn Fn(&mut Window, &mut App)>,
}

/// A project's menu: "Project settings…" after a divider (design `pag_8x0WthVvlrT8`, board S1). It opens the
/// project's settings on General, in both modes: offline the page says what it cannot load, and in Local mode it
/// carries the unavailable line. Members, Setup and Secrets are its tabs.
pub(super) fn cloud_parts(link: Option<CloudLink>, palette: Palette) -> Option<AnyElement> {
    let open = link?.open;
    let open_folder = open.clone();
    let row = super::sidebar::menu_row("project-settings", Lucide::Settings, "Project settings…", palette)
        .debug_selector(|| "project-settings".into())
        .on_click(move |_, window, cx| {
            // The click never reaches the row under the menu.
            cx.stop_propagation();
            open(Tab::General, window, cx);
        });
    Some(
        v_flex()
            .child(div().my(px(4.)).h(px(1.)).bg(palette.border))
            .child(row)
            .child(
                super::sidebar::menu_row("project-folder-trust", Lucide::Shield, "Folder trust…", palette)
                    .debug_selector(|| "project-folder-trust".into())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        open_folder(Tab::Computer, window, cx);
                    }),
            )
            .into_any_element(),
    )
}

/// The two chips a project row can show (design `pag_i8xeH4ovaaSN`): its saved script is being checked, or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chip {
    Verifying,
    Failed,
}

/// A project row's setup status chip. Verifying is an arc and a word; Failed a red dot and a word on a faint red
/// fill. A click opens the page on Setup. Nothing shows until the status is read, and
/// nothing shows in Local mode.
///
/// Only a project's own saved script shows a chip (`chip_of`): a project with none runs the Nexus default and is
/// ready as it is, and a passed or unchecked script needs nothing from the person.
pub(super) fn status_slot(link: Option<CloudLink>, palette: Palette) -> Option<AnyElement> {
    let link = link?;
    if link.cloud.unavailable().is_some() {
        return None;
    }
    let id = SharedString::from(format!("project-status-{}", link.row));
    let setup = link.setup?;
    let status = chip_of(&setup)?;
    let to_github = chip_opens_github(&setup);
    // The chip says Failed or Verifying in words, so it needs no tooltip, except when a click would go somewhere
    // unexpected: a failed GitHub connection opens Settings, and the tooltip says why.
    let tip = to_github.then(|| chip_tip(&setup));
    let mark_id = format!("project-setup-{}", link.row);
    let chip = h_flex()
        .id(id)
        .debug_selector(move || format!("project-status-{}", chip_key(status)))
        .flex_none()
        .h(px(20.))
        .gap(px(4.))
        .rounded(px(crate::tokens::radius::INLINE))
        .text_size(px(11.5))
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(|style| style.bg(palette.selected))
        .map(|chip| match status {
            Chip::Verifying => chip
                .px(px(6.))
                .child(verifying_mark(&mark_id, palette))
                .child("Verifying"),
            Chip::Failed => chip
                .px(px(6.))
                .bg(palette.status_failed.opacity(0.10))
                .text_color(palette.foreground)
                .child(div().flex_none().size(px(6.)).rounded(px(3.)).bg(palette.status_failed))
                .child("Failed"),
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            if to_github {
                (link.connect_github)(window, cx);
            } else {
                (link.open)(Tab::Setup, window, cx);
            }
        })
        .when_some(tip, |chip, tip| chip.tip_status(tip));
    Some(chip.into_any_element())
}

/// The Verifying chip's arc: a running session's spinner (`sidebar_marks`). In the sidebar's list it turns over the
/// list, so its frames never draw the sidebar again; anywhere else it turns in place. A plain icon stood still.
fn verifying_mark(id: &str, palette: Palette) -> AnyElement {
    use crate::code::Status;
    super::sidebar_marks::still(id, Status::Running, palette)
        .unwrap_or_else(|| super::sidebar_marks::moving(id, Status::Running, palette))
}

/// The chip a project row shows, if any: only for a script saved for the project (`current_version`), while its
/// check runs or after it failed. A project with no saved script shows nothing, whatever an older check said (the
/// Gateway once reported "No setup script" as failed).
pub(super) fn chip_of(setup: &Setup) -> Option<Chip> {
    setup.current_version?;
    match setup.status? {
        SetupStatus::Verifying => Some(Chip::Verifying),
        SetupStatus::Failed => Some(Chip::Failed),
        SetupStatus::Ok | SetupStatus::Unknown => None,
    }
}

/// The chip's debug name, for tests.
fn chip_key(chip: Chip) -> &'static str {
    match chip {
        Chip::Verifying => "verifying",
        Chip::Failed => "failed",
    }
}

/// Why a check failed when Nexus's own GitHub connection could not clone the project ([`SetupFailure::GithubConnection`]).
pub(super) const GITHUB_CONNECTION_WHY: &str = "Nexus's GitHub connection is missing or can't read this project's repositories, so the check could not clone them.";
/// Which connection that is: the one in Settings, not the `gh` sign-in on a machine, which may work fine.
pub(super) const GITHUB_CONNECTION_WHERE: &str =
    "Connect GitHub in Settings › Cloud. The gh sign-in on your machines is a separate connection.";

/// What a click on a Failed chip opens: Settings › Cloud when Nexus's GitHub connection failed the check, else Setup.
pub(super) fn chip_opens_github(setup: &Setup) -> bool {
    setup.failure() == Some(SetupFailure::GithubConnection)
}

/// What a chip's hover says. New cloud sessions run the latest saved version, so a failed one fails their setup too.
pub(super) fn chip_tip(setup: &Setup) -> SharedString {
    let current = setup.current_version.map_or_else(
        || "The setup script".to_string(),
        |version| format!("Setup version {version}"),
    );
    if chip_opens_github(setup) {
        return format!(
            "{current} wasn't checked. {GITHUB_CONNECTION_WHY} {GITHUB_CONNECTION_WHERE} Click to open Settings."
        )
        .into();
    }
    let line = match setup.status {
        Some(SetupStatus::Failed) => {
            let step = setup
                .failed_step
                .as_deref()
                .map(|step| format!(" at {step}"))
                .unwrap_or_default();
            format!("{current} failed{step}. New cloud sessions run it, so their setup fails too.")
        }
        _ => format!("{current} is being checked on a clean cloud machine."),
    };
    format!("{line} Click to open Setup.").into()
}

#[cfg(test)]
#[path = "projects_mode_tests.rs"]
mod tests;
