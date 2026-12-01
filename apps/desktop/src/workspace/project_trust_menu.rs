use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::claude_trust::{ClaudeTrust, Found};
use nexus_workbench::event::SessionAgent;
use serde_json::json;

use super::claude_trust::trust_reply;
use super::overlay::OverlaySlot;
use super::sidebar::menu_row_with_icon_color;
use super::{Workspace, menu_item_hover};
use crate::code::Status;
use crate::i18n::tr;
use crate::palette::Palette;

struct RowFocus {
    handle: FocusHandle,
    hovered: bool,
    _listeners: [Subscription; 2],
}

impl Workspace {
    pub(super) fn read_project_menu_trust(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.claude_trust.menu_ids = ids.to_vec();
        self.claude_trust.menu_reading.clear();
        self.claude_trust.menu_answers.clear();
        for id in ids {
            self.read_project_trust(id.clone(), cx);
        }
        cx.notify();
    }

    pub(super) fn read_project_trust(&mut self, id: String, cx: &mut Context<Self>) {
        // The write starts a fresh read when it finishes.
        if self.claude_trust.saving.contains(&id) {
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

    fn project_trust_saving(&self, ids: &[String]) -> bool {
        ids.iter().any(|id| self.claude_trust.saving.contains(id))
    }

    fn set_menu_project_trust(&mut self, ids: &[String], answered: &[String], trusted: bool, cx: &mut Context<Self>) {
        if self.project_trust_saving(ids) {
            return;
        }
        self.overlay.close_project_menu();
        let targets: Vec<_> = answered
            .iter()
            .filter_map(|id| self.runs(id).map(|runs| (id.clone(), runs)))
            .collect();
        if targets.len() == answered.len() {
            self.save_project_trust(targets, trusted, true, cx);
        } else {
            self.refuse_read_only();
            cx.notify();
        }
    }

    pub(super) fn render_project_trust(
        &self,
        lead: &str,
        ids: &[String],
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        if self.project_trust_saving(ids) {
            return Some(
                trust_row(Lucide::Shield, tr("Saving…"), palette.icon)
                    .debug_selector(|| "project-trust".into())
                    .cursor_default()
                    .opacity(0.6)
                    .on_click(|_, _, cx| cx.stop_propagation()),
            );
        }
        let answered: Vec<_> = ids
            .iter()
            .filter(|id| self.claude_trust.menu_answers.contains(*id))
            .cloned()
            .collect();
        let answers = || answered.iter().filter_map(|id| self.claude_trust.read.get(id));
        let (trusted, label) = trust_action(answers())?;
        let running = self
            .projects
            .iter()
            .filter(|copy| ids.contains(&copy.id))
            .flat_map(|copy| &copy.sessions)
            .any(|session| {
                matches!(session.agent, SessionAgent::Claude | SessionAgent::Opencode)
                    && (session.live || session.status == Status::Running)
            });
        let tip = trust_tip(trusted, running, answers());
        let ids = ids.to_vec();
        let (icon, color) = if trusted {
            (Lucide::ShieldAlert, palette.warning)
        } else {
            (Lucide::ShieldOff, palette.icon)
        };

        let state = window.use_keyed_state(
            SharedString::from(format!("project-trust-focus-{lead}")),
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
        let focused = row.handle.is_focused(window);
        let show_tip = row.hovered || focused;
        Some(
            trust_row(icon, tr(label), color)
                .cursor_pointer()
                .hover(|style| menu_item_hover(style, palette))
                .debug_selector(move || {
                    if focused {
                        "project-trust-focused"
                    } else {
                        "project-trust"
                    }
                    .into()
                })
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
                    this.set_menu_project_trust(&ids, &answered, trusted, cx);
                }))
                .when(show_tip, |row| row.child(trust_popup(tip, palette))),
        )
    }
}

fn trust_row(icon: Lucide, label: SharedString, color: Hsla) -> Stateful<Div> {
    let text = div().debug_selector(|| label.to_string()).child(label);
    menu_row_with_icon_color("project-trust", icon, text, color)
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
            found.hooks = found.hooks.max(settings.hooks);
            found.allowed = found.allowed.max(settings.allowed);
            found.mcp_servers = found.mcp_servers.max(settings.mcp_servers);
            found.other |= settings.other;
            found.extras = found.extras.max(settings.extras);
            found.plugins = found.plugins.max(settings.plugins);
        }
        if found.asks() {
            sentences.push(tr("Turns on {summary}.").replace("{summary}", &found.summary()));
        }
        if running {
            sentences.push(tr("Running sessions use this after they restart.").to_string());
        }
        sentences.push(tr("Subsessions from other projects are no longer refused here.").to_string());
    } else {
        if running {
            sentences.push(tr("Running sessions keep the project's settings until they restart.").to_string());
        }
        sentences.push(tr("New cross-project subsessions here are refused.").to_string());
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
