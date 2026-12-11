//! Delete a Gateway project from its menu (design `pag_xWzpED6ILZcB`). The row asks first, in a dialog that says what
//! goes for everyone and what stays on this computer. Deleting… holds the dialog until the Gateway answers, and a
//! refusal stays in it with Try again. Once deleted, the project's folders here show under "On this computer", tagged
//! "Deleted from {org}", and a notice says what stayed. A project that leaves from elsewhere gets the same tag and its
//! own notice, once (`models/gateway_project_delete.rs`).

use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::glyph;
use super::new_project_view::{dialog_reveal, dialog_shell, line, title_row};
use super::project_dialog::view::project_button;
use crate::code::CodeProject;
use crate::models::gateway_project_delete::{Deleting, Left};
use crate::palette::Palette;
use crate::workspace::overlay::OverlaySlot as _;

/// How long the notice after a delete stays (design M2).
pub(super) const NOTICE_STAY: Duration = Duration::from_secs(8);

/// The delete the dialog asks about.
pub(super) struct AskDelete {
    /// The Gateway project's id.
    pub id: String,
    /// Its name as shown when asked.
    pub name: String,
    /// When the dialog opened, for its fade.
    pub opened: Instant,
}

/// "Your 2 sessions stay on this computer." None with no session here.
pub(super) fn stays_line(sessions: usize) -> Option<String> {
    match sessions {
        0 => None,
        1 => Some("Your session stays on this computer.".to_string()),
        n => Some(format!("Your {n} sessions stay on this computer.")),
    }
}

/// What the notice says once project `name` left `org`: `by_me` when the person deleted it here.
pub(super) fn notice_text(name: &str, org: &str, by_me: bool, sessions: usize) -> String {
    let lead = if by_me {
        format!("{name} was deleted from {org}.")
    } else {
        format!("{name} is no longer in {org}.")
    };
    match stays_line(sessions) {
        Some(stays) => format!("{lead} {stays}"),
        None => lead,
    }
}

/// The tag on a folder's row under "On this computer" once its project left.
pub(super) fn tag_text(left: &Left, org: &str) -> String {
    if left.by_me {
        format!("Deleted from {org}")
    } else {
        format!("No longer in {org}")
    }
}

impl Workspace {
    /// Ask before deleting Gateway project `id`, from its menu. Offline, or for someone who isn't its admin, the row is
    /// off and nothing opens.
    pub(super) fn ask_delete_gateway_project(&mut self, id: &str, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        let mode = self.org_scope.projects_mode.read(cx);
        if !mode.can_delete(id) {
            cx.notify();
            return;
        }
        let Some(name) = mode
            .gateway_projects()
            .and_then(|listed| listed.projects.iter().find(|project| project.id == id))
            .map(|project| mode.name_of(project))
        else {
            return;
        };
        self.groups.gateway_delete = Some(AskDelete {
            id: id.to_string(),
            name,
            opened: Instant::now(),
        });
        cx.notify();
    }

    /// Delete (or Try again): the dialog shows Deleting… until the Gateway answers.
    pub(super) fn confirm_gateway_delete(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.groups.gateway_delete.as_ref().map(|ask| ask.id.clone()) else {
            return;
        };
        let gateway = self.projects_gateway();
        self.org_scope
            .projects_mode
            .update(cx, |mode, cx| mode.delete(&id, gateway, cx));
    }

    /// Cancel, or a click away. While Deleting… the dialog stays: the delete can't be called back.
    pub(super) fn close_gateway_delete(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.groups.gateway_delete.as_ref().map(|ask| ask.id.clone()) else {
            return;
        };
        let sending = matches!(
            self.org_scope.projects_mode.read(cx).deleting(&id),
            Some(Deleting::Sending)
        );
        if sending {
            return;
        }
        self.org_scope
            .projects_mode
            .update(cx, |mode, _| mode.forget_delete(&id));
        self.groups.gateway_delete = None;
        cx.notify();
    }

    /// The Gateway deleted project `id` as the person asked: the dialog closes, its folders here unlink and show under
    /// "On this computer", and the notice says what stayed.
    pub(super) fn gateway_project_deleted(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.groups.gateway_delete.as_ref().is_some_and(|ask| ask.id == id) {
            self.groups.gateway_delete = None;
        }
        self.link_project_folders(cx);
        let org = self.org_shown(cx);
        let said = self.gateway_view(cx).and_then(|view| {
            let left = view_left(&view, id)?;
            Some(notice_text(&left.project.name, &org, true, view.sessions_here(id)))
        });
        if let Some(text) = said {
            self.show_notice(text, None, NOTICE_STAY, cx);
        }
        cx.notify();
    }

    /// Projects that left the list from elsewhere: a notice for one whose folders are here. Nothing for one that
    /// never was on this computer.
    pub(super) fn say_left_projects(&mut self, cx: &mut Context<Self>) {
        let fresh = self
            .org_scope
            .projects_mode
            .update(cx, |mode, _| mode.take_fresh_left());
        if fresh.is_empty() {
            return;
        }
        let org = self.org_shown(cx);
        let said: Vec<String> = self
            .gateway_view(cx)
            .map(|view| {
                fresh
                    .iter()
                    .filter(|left| view.has_folder_here(&left.project.id))
                    .map(|left| notice_text(&left.project.name, &org, false, view.sessions_here(&left.project.id)))
                    .collect()
            })
            .unwrap_or_default();
        // One notice at a time: the last one says it.
        if let Some(text) = said.into_iter().next_back() {
            self.show_notice(text, None, NOTICE_STAY, cx);
        }
    }

    /// The tag on folder `project`'s row under "On this computer", once its Gateway project left.
    pub(super) fn left_tag(&self, project: &CodeProject, cx: &App) -> Option<String> {
        let view = self.gateway_view(cx)?;
        let left = view.left_owner(project)?;
        Some(tag_text(left, &self.org_shown(cx)))
    }

    /// The dialog, while open.
    pub(super) fn render_gateway_delete(
        &self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ask = self.groups.gateway_delete.as_ref()?;
        let org = self.org_shown(cx);
        let state = self.org_scope.projects_mode.read(cx).deleting(&ask.id).cloned();
        let sending = matches!(state, Some(Deleting::Sending));
        let sessions = self
            .gateway_view(cx)
            .map(|view| view.sessions_here(&ask.id))
            .unwrap_or(0);
        let reveal = dialog_reveal(ask.opened, cx.background_executor().now());
        let mut body = v_flex()
            .child(
                div()
                    .text_color(palette.muted)
                    .child(format!("Everyone in {org} loses it. This can't be undone.")),
            )
            .child(section("Gone for everyone", palette))
            .child(line(
                "gateway-delete-gone",
                Lucide::CloudOff,
                palette.icon,
                "Its members, secrets, setup and repository links.",
                palette,
            ));
        if sessions > 0 {
            let what = if sessions == 1 {
                "Your session and its folder, under On this computer.".to_string()
            } else {
                format!("Your {sessions} sessions and their folders, under On this computer.")
            };
            body = body.child(section("Stays on this computer", palette)).child(line(
                "gateway-delete-stays",
                Lucide::Laptop,
                palette.icon,
                what,
                palette,
            ));
        }
        if let Some(Deleting::Refused(why)) = &state {
            body = body.child(
                line(
                    "gateway-delete-error",
                    Lucide::X,
                    palette.status_failed,
                    why.clone(),
                    palette,
                )
                .debug_selector(|| "gateway-delete-error".into()),
            );
        }
        let (label, icon): (&'static str, Option<Lucide>) = match &state {
            Some(Deleting::Sending) => ("Deleting…", Some(Lucide::LoaderCircle)),
            Some(Deleting::Refused(_)) => ("Try again", None),
            None => ("Delete project", None),
        };
        let confirm = danger_button("gateway-delete-confirm", label, icon, !sending, palette)
            .when(!sending, |button| {
                button.on_click(cx.listener(|this, _, _, cx| this.confirm_gateway_delete(cx)))
            });
        let cancel = project_button("gateway-delete-cancel", "Cancel", false, !sending, palette)
            .when(!sending, |button| {
                button.on_click(cx.listener(|this, _, _, cx| this.close_gateway_delete(cx)))
            });
        let footer = h_flex()
            .px(px(24.))
            .py(px(16.))
            .gap(px(8.))
            .justify_end()
            .border_t_1()
            .border_color(palette.border)
            .child(cancel)
            .child(confirm);
        let content = [
            title_row(
                "gateway-delete-close",
                format!("Delete {} from {org}?", ask.name),
                !sending,
                palette,
                cx.listener(|this, _, _, cx| this.close_gateway_delete(cx)),
            )
            .into_any_element(),
            div().px(px(24.)).pb(px(20.)).child(body).into_any_element(),
            footer.into_any_element(),
        ];
        Some(dialog_shell(
            "gateway-delete",
            "gateway-delete-panel",
            440.,
            palette,
            reveal,
            window,
            cx.listener(|this, _, _, cx| this.close_gateway_delete(cx)),
            content,
        ))
    }
}

/// The project `id` among those that left, in `view`'s model.
fn view_left<'a>(view: &super::gateway_groups::GatewayGroups<'a>, id: &str) -> Option<&'a Left> {
    view.left_projects().iter().find(|left| left.project.id == id)
}

/// A quiet heading over the dialog's lines.
fn section(text: &'static str, palette: Palette) -> Div {
    div()
        .mt(px(16.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.secondary)
        .child(text)
}

/// The delete pill: the one place the danger hue shows (design D2), tinted rather than filled.
fn danger_button(
    id: &'static str,
    label: &'static str,
    icon: Option<Lucide>,
    enabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    project_button(id, label, false, enabled, palette)
        .gap(px(6.))
        .when(enabled, |button| {
            button
                .text_color(palette.destructive)
                .bg(palette.destructive.opacity(0.12))
                .hover(|style| style.bg(palette.destructive.opacity(0.18)))
        })
        .when_some(icon, |button, icon| {
            button.child(glyph(icon, palette.faint).size(px(12.)))
        })
}
