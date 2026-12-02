use futures::future::join_all;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::Sharing;
use nexus_workbench::claude_trust::ClaudeTrust;
use serde_json::json;

use super::claude_trust::trust_reply;
use super::overlay::OverlaySlot;
use super::project_memory_menu::{CHOICES, memory_row, selected, sharing_reply};
use super::sidebar::menu_row_with_icon_color;
use super::{Workspace, menu_item_hover};
use crate::i18n::tr;
use crate::palette::Palette;

struct RowFocus {
    handle: FocusHandle,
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
        let answers = answered.iter().filter_map(|id| self.claude_trust.read.get(id));
        let (trusted, label) = trust_action(answers)?;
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
                    _listeners: [on_focus, on_blur],
                }
            },
        );
        let row = state.read(cx);
        let focused = row.handle.is_focused(window);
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
                .track_focus(&row.handle)
                .tab_index(0)
                .focus_visible(|style| menu_item_hover(style, palette))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_menu_project_trust(&ids, &answered, trusted, cx);
                })),
        )
    }

    /// Read the projects' Memory choices as the menu opens (`project_memory_menu.rs`).
    pub(super) fn read_project_menu_memory(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.claude_trust.memory.menu_ids = ids.to_vec();
        self.claude_trust.memory.reading.clear();
        self.claude_trust.memory.answered.clear();
        for id in ids {
            if self.claude_trust.memory.saving.contains(id) {
                continue;
            }
            let Some(runs) = self.runs(id) else {
                continue;
            };
            let answer = runs.call("wb_project_memory_sharing", json!({ "projectId": id }));
            let task_id = id.clone();
            let task = cx.spawn(async move |this, cx| {
                let answer = sharing_reply(answer).await;
                this.update(cx, |this, cx| {
                    this.claude_trust.memory.reading.remove(&task_id);
                    if let Ok(sharing) = answer {
                        this.claude_trust.memory.answered.insert(task_id.clone());
                        this.claude_trust.memory.read.insert(task_id, sharing);
                        cx.notify();
                    }
                })
                .ok();
            });
            self.claude_trust.memory.reading.insert(id.clone(), task);
        }
    }

    fn save_project_memory(&mut self, ids: &[String], sharing: Sharing, cx: &mut Context<Self>) {
        let menu = &self.claude_trust.memory;
        if ids.iter().any(|id| menu.saving.contains(id)) {
            return;
        }
        let changed: Vec<_> = ids
            .iter()
            .filter(|id| menu.answered.contains(*id) && menu.read.get(*id) != Some(&sharing))
            .collect();
        if changed.is_empty() {
            return;
        }
        self.overlay.close_project_menu();
        let targets: Vec<_> = changed
            .iter()
            .filter_map(|id| self.runs(id).map(|runs| ((*id).clone(), runs)))
            .collect();
        if targets.len() != changed.len() {
            self.refuse_read_only();
            cx.notify();
            return;
        }
        let replies = targets
            .into_iter()
            .map(|(id, runs)| {
                self.claude_trust.memory.saving.insert(id.clone());
                let reply = runs.call(
                    "wb_project_memory_sharing_set",
                    json!({ "projectId": id, "sharing": sharing }),
                );
                async move { (id, sharing_reply(reply).await) }
            })
            .collect::<Vec<_>>();
        cx.spawn(async move |this, cx| {
            let results = join_all(replies).await;
            this.update(cx, |this, cx| {
                for (id, result) in results {
                    this.claude_trust.memory.saving.remove(&id);
                    match result {
                        Ok(saved) => {
                            this.claude_trust.memory.read.insert(id, saved);
                            // Notes never move on their own: say so, and where to move them.
                            this.composer_note =
                                Some(tr("Move existing notes in Settings › This computer › Shared memory."));
                        }
                        Err(error) => {
                            let note = tr("Memory did not change: {error}").replace("{error}", &error);
                            this.composer_note = Some(note.into());
                        }
                    }
                }
                if this.overlay.project_menu().is_some() {
                    let ids = this.claude_trust.memory.menu_ids.clone();
                    this.read_project_menu_memory(&ids, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The Memory row, once every project's choice has been read.
    pub(super) fn render_project_memory(
        &self,
        ids: &[String],
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        use gpui_kit::component::v_flex;

        if ids.is_empty() {
            return None;
        }
        if ids.iter().any(|id| self.claude_trust.memory.saving.contains(id)) {
            return Some(
                v_flex().child(
                    memory_row("project-memory-saving", tr("Saving…"), false, palette.icon)
                        .cursor_default()
                        .opacity(0.6)
                        .on_click(|_, _, cx| cx.stop_propagation()),
                ),
            );
        }
        let choices: Vec<_> = ids
            .iter()
            .filter(|id| self.claude_trust.memory.answered.contains(*id))
            .filter_map(|id| self.claude_trust.memory.read.get(id).copied())
            .collect();
        if choices.is_empty() {
            return None;
        }
        Some(v_flex().children(CHOICES.map(|(sharing, id, label)| {
            let ids = ids.to_vec();
            let checked = selected(&choices, sharing);
            memory_row(id, tr(label), checked, palette.icon)
                .when(!checked, |row| {
                    row.cursor_pointer().hover(|style| menu_item_hover(style, palette))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if !checked {
                        this.save_project_memory(&ids, sharing, cx);
                    }
                }))
        })))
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

#[cfg(test)]
#[path = "project_trust_menu_tests.rs"]
mod tests;
