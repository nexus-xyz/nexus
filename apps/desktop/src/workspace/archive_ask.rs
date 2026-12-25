//! The question before an archive that takes cloud sessions with it. A cloud session archives by deleting its machine,
//! and its conversation goes with the machine, so nothing brings it back. Every archive of one asks here first: the row's
//! and the top bar's menu, "Archive with subsessions", the select bar and the shortcut. Nothing stops and nothing leaves
//! before the person says yes, and Cancel keeps every session of that archive, the ones on this computer too.
//!
//! An archive with no cloud session goes at once: it has Undo (`archive.rs`).

use std::time::Instant;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::new_project_view::{dialog_reveal, dialog_shell, title_row};
use super::overlay::{Overlay, OverlaySlot as _};
use super::project_dialog::view::project_button;
use crate::cloud::words::{ArchiveQuestion, archive_question};
use crate::palette::Palette;

/// Sessions on their way to the archive together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Archiving {
    pub(super) ids: Vec<String>,
    /// A session and every one below it, the session first: what still runs in the tree stops before it archives.
    pub(super) tree: bool,
}

/// The open question.
pub(super) struct ArchiveAsk {
    archiving: Archiving,
    question: ArchiveQuestion,
    /// When it opened, for its fade.
    opened: Instant,
    /// Cancel, then the button that archives. Cancel has the focus first, so Enter deletes nothing by itself.
    controls: [FocusHandle; 2],
    /// What had the focus before.
    before: Option<FocusHandle>,
}

impl ArchiveAsk {
    /// Archive `archiving`: at once when no cloud session goes with it, else once the person said yes.
    pub(super) fn start(
        workspace: &mut Workspace,
        archiving: Archiving,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(question) = question(workspace, &archiving.ids) else {
            workspace.archive_now(archiving, window, cx);
            return;
        };
        let ask = Self::new(archiving, question, window, cx);
        window.focus(&ask.controls[0], cx);
        workspace.open_overlay(Overlay::ArchiveAsk(ask));
        cx.notify();
    }

    fn new(
        archiving: Archiving,
        question: ArchiveQuestion,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> ArchiveAsk {
        ArchiveAsk {
            archiving,
            question,
            opened: cx.background_executor().now(),
            controls: [cx.focus_handle(), cx.focus_handle()],
            before: window.focused(cx),
        }
    }

    /// An open question, for the Esc tests.
    #[cfg(test)]
    pub(super) fn sample(window: &mut Window, cx: &mut Context<Workspace>) -> ArchiveAsk {
        let archiving = Archiving {
            ids: vec!["session".into()],
            tree: false,
        };
        Self::new(archiving, archive_question("Session", 1, 0), window, cx)
    }

    /// The focus goes back to where it was.
    pub(super) fn give_focus_back(&self, window: &mut Window, cx: &mut App) {
        if let Some(before) = &self.before {
            window.focus(before, cx);
        }
    }

    /// The question closes. What it asked about, for the one who goes on.
    fn close(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) -> Option<Archiving> {
        let ask = workspace.overlay.close_archive_ask()?;
        ask.give_focus_back(window, cx);
        cx.notify();
        Some(ask.archiving)
    }

    /// Tab moves between the two buttons, and never to what is behind the question.
    fn tab(&self, window: &mut Window, cx: &mut App) {
        let next = usize::from(self.controls[0].is_focused(window));
        window.focus(&self.controls[next], cx);
    }

    /// The question, while open.
    pub(super) fn render(
        workspace: &Workspace,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<AnyElement> {
        let ask = workspace.overlay.archive_ask()?;
        let reveal = dialog_reveal(ask.opened, cx.background_executor().now());
        let cancel = project_button("archive-ask-cancel", "Cancel", false, true, palette)
            .track_focus(&ask.controls[0])
            .on_click(cx.listener(|this, _, window, cx| {
                Self::close(this, window, cx);
            }));
        let go = project_button("archive-ask-go", ask.question.action, false, true, palette)
            .track_focus(&ask.controls[1])
            .text_color(palette.destructive)
            .bg(palette.destructive.opacity(0.12))
            .hover(|style| style.bg(palette.destructive.opacity(0.18)))
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(archiving) = Self::close(this, window, cx) {
                    this.archive_now(archiving, window, cx);
                }
            }));
        let footer = h_flex()
            .id("archive-ask-footer")
            .px(px(24.))
            .py(px(16.))
            .gap(px(8.))
            .justify_end()
            .border_t_1()
            .border_color(palette.border)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab"
                    && let Some(ask) = this.overlay.archive_ask()
                {
                    ask.tab(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(cancel)
            .child(go);
        let content = [
            title_row(
                "archive-ask-close",
                ask.question.title.clone(),
                true,
                palette,
                cx.listener(|this, _, window, cx| {
                    Self::close(this, window, cx);
                }),
            )
            .into_any_element(),
            div()
                .px(px(24.))
                .pb(px(20.))
                .text_color(palette.muted)
                .child(ask.question.text.clone())
                .into_any_element(),
            footer.into_any_element(),
        ];
        Some(dialog_shell(
            "archive-ask",
            "archive-ask-panel",
            440.,
            palette,
            reveal,
            window,
            cx.listener(|this, _, window, cx| {
                Self::close(this, window, cx);
            }),
            content,
        ))
    }
}

/// What to ask before sessions `ids` archive. `None` when no cloud machine goes with them: a machine that is on its way
/// out already was asked about.
fn question(workspace: &Workspace, ids: &[String]) -> Option<ArchiveQuestion> {
    let (cloud, others): (Vec<&String>, Vec<&String>) =
        ids.iter().partition(|id| workspace.cloud_machine_for(id).is_some());
    let cloud: Vec<(&String, String)> = cloud
        .into_iter()
        .filter_map(|id| Some((id, workspace.cloud_machine_for(id)?)))
        .filter(|(_, machine)| !workspace.cloud_ui.ending.holds(machine))
        .collect();
    let (first, machine) = cloud.first()?;
    let title = workspace.cloud_title(first, machine);
    // One whose machine is gone is only forgotten here: nothing to bring back.
    let others = others.iter().filter(|id| !workspace.lost_cloud_child(id)).count();
    Some(archive_question(&title, cloud.len(), others))
}
