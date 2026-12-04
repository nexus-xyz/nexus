//! Delete project, from the sidebar's project menu or the trash on an archived project's row. It asks first, in the
//! menu's place or the row's. The project then leaves the list on its computer (`wb_project_remove`): its sessions
//! move to Archived, and its folder on disk stays.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::overlay::OverlaySlot as _;
use super::sidebar::menu_row;
use super::{Workspace, row_exit};
use crate::i18n::tr;
use crate::palette::Palette;

pub(super) const QUESTION: &str = "Delete this project?";
pub(super) const WHAT_HAPPENS: &str =
    "It leaves your list. Its sessions move to Archived, and its folder stays on disk.";

/// The notice once the project's computers answered: deleted, or why not.
pub(super) fn answer_text(name: &str, answers: &[Result<serde_json::Value, String>]) -> String {
    match answers.iter().find_map(|answer| answer.as_ref().err()) {
        None => format!("Deleted {name}. Its sessions are in Archived."),
        Some(error) => format!("{name} was not deleted: {error}"),
    }
}

impl Workspace {
    /// Ask before deleting project `id`: its menu, or its archived row, shows the question in its place.
    pub(super) fn ask_delete_project(&mut self, id: &str, cx: &mut Context<Self>) {
        self.project_delete = Some(id.to_string());
        cx.notify();
    }

    /// The question, with Cancel and Delete. `ids` are the project's members, one per computer that has it.
    pub(super) fn render_project_delete(
        &self,
        name: &str,
        ids: &[String],
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cancel = menu_row("project-delete-cancel", Lucide::X, tr("Cancel"), palette)
            .debug_selector(|| "project-delete-cancel".into())
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.project_delete = None;
                cx.notify();
            }));
        let delete = {
            let (name, ids) = (name.to_string(), ids.to_vec());
            menu_row("project-delete-confirm", Lucide::Trash, tr("Delete"), palette)
                .debug_selector(|| "project-delete-confirm".into())
                .text_color(palette.destructive)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.delete_project(name.clone(), ids.clone(), cx);
                }))
        };
        v_flex()
            .debug_selector(|| "project-delete".into())
            .child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(palette.foreground)
                    .child(tr(QUESTION)),
            )
            .child(
                div()
                    .px(px(8.))
                    .pb(px(6.))
                    .text_color(palette.muted)
                    .child(tr(WHAT_HAPPENS)),
            )
            .child(h_flex().gap(px(6.)).justify_end().child(cancel).child(delete))
    }

    /// Removes the project from each computer that has it, then says how that went.
    pub(super) fn delete_project(&mut self, name: String, ids: Vec<String>, cx: &mut Context<Self>) {
        self.project_delete = None;
        self.overlay.close_project_menu();
        let mut answers = Vec::new();
        for id in ids {
            match self.runs(&id) {
                Some(runs) => answers.push(runs.call("wb_project_remove", serde_json::json!({ "projectId": id }))),
                None => {
                    self.refuse_read_only(cx);
                    cx.notify();
                    return;
                }
            }
        }
        cx.spawn(async move |this, cx| {
            let answers: Vec<_> = futures::future::join_all(answers)
                .await
                .into_iter()
                .map(|answer| answer.unwrap_or_else(|_| Err("The command's answer was lost.".to_string())))
                .collect();
            let shown = this.update(cx, |this, cx| {
                this.show_notice(answer_text(&name, &answers), None, row_exit::DELETED_STAY, cx);
                this.refresh_code(cx);
                cx.notify();
            });
            if let Err(error) = shown {
                eprintln!("nexus-desktop-gpui: the project delete's answer had no window: {error}");
            }
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::answer_text;

    #[test]
    fn the_notice_says_deleted_only_when_every_computer_removed_it() {
        assert_eq!(
            answer_text("nexus", &[Ok(serde_json::Value::Null)]),
            "Deleted nexus. Its sessions are in Archived."
        );
        let refused = [Ok(serde_json::Value::Null), Err("No such project.".to_string())];
        assert_eq!(
            answer_text("nexus", &refused),
            "nexus was not deleted: No such project."
        );
    }
}
