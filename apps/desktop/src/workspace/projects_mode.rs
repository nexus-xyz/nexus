//! The project cloud parts that the projects mode (`models/projects_mode.rs`) decides. In Local mode they are drawn
//! greyed with one quiet line and do nothing. In Gateway mode they are drawn enabled; they open nothing yet.
//!
//! Each part takes the window's [`Cloud`] (`Workspace::project_cloud`, `org_scope.rs`): `None` draws nothing.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::gateway::Account;
use crate::models::projects_mode::{Mode, unavailable_line};
use crate::palette::Palette;

/// The opacity of a part that is drawn but unavailable, as other unavailable controls in the app.
pub(super) const UNAVAILABLE: f32 = 0.4;
/// The setup line key of the unavailable note: nobody in the app can fix it, so nothing waits on it.
const NOTE_KEY: &str = "projects:off";
const CLOUD_DEFAULT: &str = "Cloud by default for this project";
const CLOUD_DEFAULT_HINT: &str = "New sessions here start in the cloud";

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

/// One of a project's cloud parts in its menu.
struct Part {
    id: &'static str,
    icon: Lucide,
    label: &'static str,
}

const MENU_PARTS: [Part; 3] = [
    Part {
        id: "project-members",
        icon: Lucide::Users,
        label: "Members",
    },
    Part {
        id: "project-setup",
        icon: Lucide::Wrench,
        label: "Setup",
    },
    Part {
        id: "project-secrets",
        icon: Lucide::KeyRound,
        label: "Secrets",
    },
];

/// A project's menu: Members, Setup and Secrets, after a divider; greyed with the line in Local mode, and with the
/// reason while `offline` in Gateway mode (`models/gateway_projects.rs`).
pub(super) fn cloud_parts(cloud: Option<Cloud>, offline: bool, palette: Palette) -> Option<AnyElement> {
    let off = cloud?
        .unavailable()
        .or_else(|| offline.then(|| super::gateway_rows::OFFLINE_REASON.into()));
    let rows = MENU_PARTS.iter().map(|part| {
        let row = if off.is_some() {
            unavailable(super::sidebar::menu_row_still(part.id, part.icon, part.label, palette))
        } else {
            super::sidebar::menu_row(part.id, part.icon, part.label, palette)
        };
        // A click does nothing yet in either mode, and never reaches the row under the menu.
        row.on_click(|_, _, cx| cx.stop_propagation()).into_any_element()
    });
    Some(
        v_flex()
            .child(div().my(px(4.)).h(px(1.)).bg(palette.border))
            .children(rows)
            .when_some(off, |column, line| column.child(note(line, palette)))
            .into_any_element(),
    )
}

/// The run-location menu's "Cloud by default for this project" row; greyed with the line in Local mode.
pub(super) fn cloud_default_row(cloud: Option<Cloud>, palette: Palette) -> Option<AnyElement> {
    let off = cloud?.unavailable();
    let row = if off.is_some() {
        unavailable(super::code_dock::menu_row_still(
            "launch-machine-cloud-default",
            CLOUD_DEFAULT.into(),
            Some(CLOUD_DEFAULT_HINT.into()),
            false,
            palette,
        ))
    } else {
        super::code_dock::menu_row(
            "launch-machine-cloud-default",
            CLOUD_DEFAULT.into(),
            Some(CLOUD_DEFAULT_HINT.into()),
            false,
            palette,
        )
    }
    .on_click(|_, _, cx| cx.stop_propagation());
    Some(match off {
        Some(line) => v_flex().child(row).child(note(line, palette)).into_any_element(),
        None => row.into_any_element(),
    })
}

/// A project row's status chip slot, the size of the chip it will hold. Greyed, with the line as its tooltip, in Local
/// mode.
pub(super) fn status_slot(cloud: Option<Cloud>, project: &str, palette: Palette) -> Option<AnyElement> {
    let off = cloud?.unavailable();
    let slot = h_flex()
        .id(SharedString::from(format!("project-status-{project}")))
        .debug_selector(|| "project-status-slot".into())
        .flex_none()
        .size(px(16.))
        .justify_center()
        .child(Icon::new(Lucide::Cloud).size(px(12.)).text_color(palette.icon));
    Some(match off {
        Some(line) => unavailable(slot)
            .tooltip(move |window, cx| Tooltip::new(line.clone()).build(window, cx))
            .into_any_element(),
        None => slot.into_any_element(),
    })
}

/// The quiet line under unavailable parts: an info icon and muted text, no button, as the team sessions' line. A menu
/// is too narrow for the setup line's card, which puts its icon on a row of its own there.
fn note(line: SharedString, palette: Palette) -> impl IntoElement {
    h_flex()
        .debug_selector(|| NOTE_KEY.into())
        .items_start()
        .gap(px(8.))
        .px(px(10.))
        .pt(px(4.))
        .pb(px(6.))
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.muted)
        .child(
            div()
                .flex_none()
                .pt(px(1.5))
                .child(Icon::new(Lucide::Info).size(px(14.)).text_color(palette.icon)),
        )
        .child(div().flex_1().min_w(px(0.)).child(line))
}

/// Drawn, greyed and inert. Pass an element with no hover style: GPUI allows one per element.
fn unavailable(element: Stateful<Div>) -> Stateful<Div> {
    element.opacity(UNAVAILABLE).cursor_default()
}

#[cfg(test)]
#[path = "projects_mode_tests.rs"]
mod tests;
