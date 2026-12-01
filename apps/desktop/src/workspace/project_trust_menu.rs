use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::claude_trust::{ClaudeTrust, Found};
use serde_json::json;

use super::claude_trust::trust_reply;
use super::overlay::{Overlay, OverlaySlot};
use super::repo_groups::repo_key;
use super::sidebar::menu_row_with_icon_color;
use super::{Workspace, menu_item_hover};
use crate::code::{CodeProject, Status};
use crate::i18n::tr;
use crate::palette::Palette;

struct RowFocus {
    handle: FocusHandle,
    hovered: bool,
    _listeners: [Subscription; 2],
}

impl Workspace {
    pub(super) fn toggle_project_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.overlay.project_menu().is_some_and(|open| open == id) {
            self.overlay.close_project_menu();
            cx.notify();
        } else {
            self.open_sidebar_project_menu(id, cx);
        }
    }

    pub(super) fn open_sidebar_project_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::ProjectMenu(id.to_string()));
        self.claude_trust.menu_reading.clear();
        self.claude_trust.menu_answers.clear();
        if let Some(project) = self.projects.iter().find(|project| project.id == id) {
            let ids: Vec<_> = self.project_trust_copies(project).map(|copy| copy.id.clone()).collect();
            for id in ids {
                self.read_project_trust(id, cx);
            }
        }
        cx.notify();
    }

    fn project_trust_copies<'a>(&'a self, project: &'a CodeProject) -> impl Iterator<Item = &'a CodeProject> {
        let key = repo_key(&project.remotes);
        self.projects.iter().filter(move |copy| {
            copy.id == project.id
                || key
                    .as_ref()
                    .is_some_and(|key| repo_key(&copy.remotes).as_ref() == Some(key))
        })
    }

    fn read_project_trust(&mut self, id: String, cx: &mut Context<Self>) {
        // A pending write returns the current answer.
        if self.claude_trust.saving.contains_key(&id) {
            return;
        }
        let Some(runs) = self.runs(&id) else {
            return;
        };
        let answer = runs.call("wb_project_claude_trust", json!({ "projectId": id }));
        let task_id = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = trust_reply(answer).await;
            this.update(cx, |this, cx| {
                this.claude_trust.menu_reading.remove(&task_id);
                if let Ok(answer) = answer {
                    this.claude_trust.menu_answers.insert(task_id.clone());
                    this.claude_trust.read.insert(task_id, answer);
                    cx.notify();
                }
            })
            .ok();
        });
        self.claude_trust.menu_reading.insert(id, task);
    }

    fn set_menu_project_trust(&mut self, ids: &[String], trusted: bool, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        for id in ids {
            self.save_project_trust(id, trusted, cx);
        }
        cx.notify();
    }

    fn menu_trust_answers<'a>(&'a self, ids: &'a [String]) -> impl Iterator<Item = &'a ClaudeTrust> {
        ids.iter()
            .filter(|id| self.claude_trust.menu_answers.contains(*id))
            .filter_map(|id| self.claude_trust.read.get(id))
    }

    pub(super) fn render_project_trust(
        &self,
        project: &CodeProject,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let copies: Vec<_> = self.project_trust_copies(project).collect();
        let ids: Vec<_> = copies.iter().map(|copy| copy.id.clone()).collect();
        let (trusted, label) = trust_action(self.menu_trust_answers(&ids))?;
        let running = copies
            .iter()
            .flat_map(|copy| &copy.sessions)
            .any(|session| session.live || session.status == Status::Running);
        let tip = trust_tip(trusted, running, self.menu_trust_answers(&ids));
        let (icon, color) = if trusted {
            (Lucide::ShieldAlert, palette.warning)
        } else {
            (Lucide::ShieldOff, palette.icon)
        };

        let state = window.use_keyed_state(
            SharedString::from(format!("project-trust-focus-{}", project.id)),
            cx,
            |window, cx| {
                let handle = cx.focus_handle().tab_stop(true);
                let on_focus = cx.on_focus(&handle, window, |_, _, cx| cx.notify());
                let on_blur = cx.on_blur(&handle, window, |_, _, cx| cx.notify());
                RowFocus {
                    handle,
                    hovered: false,
                    _listeners: [on_focus, on_blur],
                }
            },
        );
        let row = state.read(cx);
        let show_tip = row.hovered || row.handle.is_focused(window);
        Some(
            menu_row_with_icon_color("project-trust", icon, tr(label), palette, color)
                .debug_selector(|| "project-trust".to_string())
                .relative()
                .track_focus(&row.handle)
                .tab_index(0)
                .focus_visible(|style| menu_item_hover(style, palette))
                .on_hover(move |hovered, _, cx| {
                    state.update(cx, |row, cx| {
                        row.hovered = *hovered;
                        cx.notify();
                    });
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_menu_project_trust(&ids, trusted, cx);
                }))
                .when(show_tip, |row| row.child(trust_popup(tip, palette))),
        )
    }
}

fn trust_action<'a>(answers: impl Iterator<Item = &'a ClaudeTrust>) -> Option<(bool, &'static str)> {
    let mut answers = answers.peekable();
    answers.peek()?;
    if answers.any(|answer| answer.trusted != Some(true)) {
        Some((true, "Trust project"))
    } else {
        Some((false, "Untrust project"))
    }
}

fn trust_tip<'a>(trusted: bool, running: bool, answers: impl Iterator<Item = &'a ClaudeTrust>) -> String {
    let mut sentences = Vec::new();
    if trusted {
        let mut found = Found::default();
        for settings in answers
            .filter(|answer| answer.trusted != Some(true))
            .flat_map(|answer| [&answer.found, &answer.opencode])
        {
            found.hooks += settings.hooks;
            found.allowed += settings.allowed;
            found.mcp_servers += settings.mcp_servers;
            found.other |= settings.other;
            found.extras += settings.extras;
            found.plugins += settings.plugins;
        }
        if found.asks() {
            sentences.push(format!("Turns on {}.", found.summary()));
        }
        if running {
            sentences.push("Running sessions use this after they restart.".into());
        }
        sentences.push("Cross-project subsessions can start here right away.".into());
    } else {
        if running {
            sentences.push("Running sessions keep the project's settings until they restart.".into());
        }
        sentences.push("New cross-project subsessions here are refused.".into());
    }
    sentences.join(" ")
}

fn trust_popup(tip: String, palette: Palette) -> impl IntoElement {
    div().absolute().left_0().top_full().child(
        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .offset(point(px(0.), px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(
                    div()
                        .id("project-trust-tip")
                        .debug_selector(|| "project-trust-tip".to_string())
                        .w(px(272.))
                        .p(px(8.))
                        .text_sm()
                        .text_color(palette.foreground)
                        .rounded(px(crate::tokens::radius::CARD))
                        .bg(palette.menu)
                        .border_1()
                        .border_color(palette.menu_ring())
                        .shadow(palette.pop_drop())
                        .child(tip),
                ),
        )
        .with_priority(2),
    )
}

#[cfg(test)]
#[path = "project_trust_menu_tests.rs"]
mod tests;
