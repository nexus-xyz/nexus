//! The sidebar's folds, kept across restarts (`sidebarFolds` in this build's settings, `paths::sidebar_folds`): the
//! projects, plain projects and sections the person folded, the lists they expanded past five rows ("Show N more"),
//! and the "Snoozed", "Settled" and "Archived" groups they opened. The sidebar reads them when it is made and writes
//! them whenever one changes ([`Sidebar::save_folds`]). The Team section keeps its own (`team_presence.rs`), and the
//! sidebar's own open or shut is `sidebarOpen` (`paths::sidebar_open`).
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::folder_motion::Transition;
use super::sidebar::Sidebar;
use crate::code::Aside;

/// What `sidebarFolds` holds. Fields this version does not know are dropped; a missing one is empty.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Folds {
    /// The folded projects, by the id the sidebar folds them by (a repository's lead, a cloud repository's key).
    pub projects: BTreeSet<String>,
    /// The folded plain projects, by their id.
    pub plain_projects: BTreeSet<String>,
    /// The folded sections, by the section's id.
    pub sections: BTreeSet<String>,
    /// The projects whose list shows all its sessions, not the first five.
    pub project_show_all: BTreeSet<String>,
    /// The sections whose list shows all its sessions, not the first five.
    pub section_show_all: BTreeSet<String>,
    /// The "Snoozed" and "Settled" groups that are open, by their label.
    pub open_aside: BTreeSet<String>,
    /// Whether the "Archived" group is open.
    pub archived_open: bool,
}

impl Folds {
    /// The folds as the person last left them; none when nothing was kept or what was kept does not read.
    pub(super) fn load() -> Folds {
        crate::paths::sidebar_folds()
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default()
    }

    fn of(sidebar: &Sidebar) -> Folds {
        Folds {
            projects: sidebar.folded_projects.iter().cloned().collect(),
            plain_projects: sidebar.folded_plain_projects.iter().cloned().collect(),
            sections: sidebar.folded_sections.iter().cloned().collect(),
            project_show_all: sidebar.project_show_all.iter().cloned().collect(),
            section_show_all: sidebar.section_show_all.iter().cloned().collect(),
            open_aside: sidebar
                .open_aside
                .iter()
                .map(|group| group.label().to_string())
                .collect(),
            archived_open: sidebar.archived_open,
        }
    }

    /// Put these folds on a sidebar just made, drawn at rest: nothing folds or opens as the app starts.
    pub(super) fn apply(&self, sidebar: &mut Sidebar) {
        sidebar.folded_projects = self.projects.iter().cloned().collect();
        sidebar.folded_plain_projects = self.plain_projects.iter().cloned().collect();
        sidebar.folded_sections = self.sections.iter().cloned().collect();
        sidebar.project_show_all = self.project_show_all.iter().cloned().collect();
        sidebar.section_show_all = self.section_show_all.iter().cloned().collect();
        sidebar.open_aside = self.open_aside.iter().filter_map(|label| aside(label)).collect();
        sidebar.archived_open = self.archived_open;
        sidebar.archived_fold_motion = Transition::settled(if self.archived_open { 1. } else { 0. });
    }
}

fn aside(label: &str) -> Option<Aside> {
    [Aside::Snoozed, Aside::Settled]
        .into_iter()
        .find(|group| group.label() == label)
}

impl Sidebar {
    /// Keep the folds for the next start, when they changed since they were last kept.
    pub(super) fn save_folds(&mut self) {
        let folds = Folds::of(self);
        if folds == self.saved_folds {
            return;
        }
        match serde_json::to_value(&folds) {
            Ok(value) => crate::paths::save_sidebar_folds(value),
            Err(error) => log::warn!("sidebar folds: {error}"),
        }
        self.saved_folds = folds;
    }

    /// Projects `ids` left the list (`project_delete.rs`): drop their fold, so the kept folds name no project that is
    /// gone, and their expanded list and motion. A project added again later starts unfolded.
    pub(super) fn forget_projects(&mut self, ids: &[String], cx: &mut gpui_kit::Context<Sidebar>) {
        for id in ids {
            self.set_project_fold(id, false, cx);
            self.project_show_all.remove(id);
            self.project_fold_motion.remove(id);
            self.project_hover_motion.remove(id);
        }
        self.save_folds();
    }
}

#[cfg(test)]
#[path = "sidebar_folds_tests.rs"]
mod tests;
