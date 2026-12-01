//! The project menu's Memory row: whether the project's agents share notes with your other projects
//! (`nexus_workbench::memory_sharing`). Separate from trusting the project's own settings (`project_trust_menu.rs`).

use std::collections::{HashMap, HashSet};

use futures::channel::oneshot;
use futures::future::join_all;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::Sharing;
use serde_json::{Value, json};

use super::overlay::OverlaySlot;
use super::sidebar::menu_row_with_icon_color;
use super::{Workspace, menu_item_hover};
use crate::i18n::tr;
use crate::palette::Palette;

/// Each project's Memory choice as the menu last read it, the reads under way, and the saves.
#[derive(Default)]
pub(super) struct MemoryMenu {
    pub(super) read: HashMap<String, Sharing>,
    pub(super) reading: HashMap<String, Task<()>>,
    pub(super) saving: HashSet<String>,
}

async fn sharing_reply(answer: oneshot::Receiver<Result<Value, String>>) -> Result<Sharing, String> {
    let value = answer.await.map_err(|_| "The answer was lost.".to_string())??;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// The row's action for the projects' choices: keep to the repository while any of them shares.
fn memory_action(choices: impl IntoIterator<Item = Sharing>) -> Option<(Sharing, &'static str)> {
    let mut choices = choices.into_iter().peekable();
    choices.peek()?;
    if choices.any(|sharing| sharing == Sharing::Shared) {
        Some((Sharing::Repository, "Memory: keep to this repository"))
    } else {
        Some((Sharing::Shared, "Memory: share across projects"))
    }
}

impl Workspace {
    /// Read the projects' choices as the menu opens.
    pub(super) fn read_project_menu_memory(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.memory_menu.reading.clear();
        for id in ids {
            if self.memory_menu.saving.contains(id) {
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
                    this.memory_menu.reading.remove(&task_id);
                    if let Ok(sharing) = answer {
                        this.memory_menu.read.insert(task_id, sharing);
                        cx.notify();
                    }
                })
                .ok();
            });
            self.memory_menu.reading.insert(id.clone(), task);
        }
    }

    fn save_project_memory(&mut self, ids: &[String], sharing: Sharing, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        let targets: Vec<_> = ids
            .iter()
            .filter_map(|id| self.runs(id).map(|runs| (id.clone(), runs)))
            .collect();
        if targets.len() != ids.len() {
            self.refuse_read_only();
            cx.notify();
            return;
        }
        let replies = targets
            .into_iter()
            .map(|(id, runs)| {
                self.memory_menu.saving.insert(id.clone());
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
                    this.memory_menu.saving.remove(&id);
                    match result {
                        Ok(saved) => {
                            this.memory_menu.read.insert(id, saved);
                            // Notes never move on their own: say so, and where to move them.
                            this.composer_note = Some(tr(
                                "Existing notes stay where they are. Move them in Settings › Shared memory.",
                            ));
                        }
                        Err(error) => {
                            let note = tr("Memory did not change: {error}").replace("{error}", &error);
                            this.composer_note = Some(note.into());
                        }
                    }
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
        if ids.iter().any(|id| self.memory_menu.saving.contains(id)) {
            return Some(
                memory_row(tr("Saving…"), palette.icon)
                    .cursor_default()
                    .opacity(0.6)
                    .on_click(|_, _, cx| cx.stop_propagation()),
            );
        }
        let choices: Option<Vec<Sharing>> = ids.iter().map(|id| self.memory_menu.read.get(id).copied()).collect();
        let (sharing, label) = memory_action(choices?)?;
        let ids = ids.to_vec();
        Some(
            memory_row(tr(label), palette.icon)
                .cursor_pointer()
                .hover(|style| menu_item_hover(style, palette))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.save_project_memory(&ids, sharing, cx);
                })),
        )
    }
}

fn memory_row(label: SharedString, color: Hsla) -> Stateful<Div> {
    let text = div().debug_selector(|| label.to_string()).child(label);
    menu_row_with_icon_color("project-memory", Lucide::Brain, text, color).debug_selector(|| "project-memory".into())
}

#[cfg(test)]
mod tests {
    use super::{Sharing, memory_action};

    #[test]
    fn the_row_offers_the_other_choice() {
        assert_eq!(memory_action([]), None);
        assert_eq!(
            memory_action([Sharing::Shared]).map(|(to, _)| to),
            Some(Sharing::Repository)
        );
        assert_eq!(
            memory_action([Sharing::Repository]),
            Some((Sharing::Shared, "Memory: share across projects"))
        );
        // A group with any project that shares offers to keep them all to their repositories.
        assert_eq!(
            memory_action([Sharing::Repository, Sharing::Shared]).map(|(to, _)| to),
            Some(Sharing::Repository)
        );
    }
}
