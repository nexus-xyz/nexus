//! The new session's section chip (board L1): which section a Code session goes in once it is made, or none, so it
//! stays in its project. A section's "+" opens New session with its section picked (`sidebar_sections.rs`); the chip
//! shows and changes that pick (`GroupsState::section_pending`). A session with no repository (No project, or a plain
//! project) has no chip: it goes where it always went.

use crate::project_groups::Section;

/// The chip's words with nothing picked: the session stays in its project.
pub(super) const NO_SECTION: &str = "No section";

/// Whether the where line shows the section chip: only for a session with a repository, picked here or in the cloud.
pub(super) fn shows(plain: bool, has_repository: bool) -> bool {
    !plain && has_repository
}

/// The section picked for the next session, when it still exists: a section deleted meanwhile picks none.
pub(super) fn picked<'a>(sections: &'a [Section], pending: Option<&str>) -> Option<&'a Section> {
    let pending = pending?;
    sections.iter().find(|section| section.id == pending)
}

/// The chip's words: the picked section's name, else "No section".
pub(super) fn chip_label(sections: &[Section], pending: Option<&str>) -> String {
    picked(sections, pending).map_or_else(|| NO_SECTION.to_string(), |section| section.name.clone())
}

/// A row of the chip's menu: a section, or, with `id` None, the project itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    pub id: Option<String>,
    pub name: String,
    pub picked: bool,
}

/// The menu's rows, as the session menu's Move to section lists them: each section in the sidebar's order, then the
/// project, `project`, checked while no section is picked.
pub(super) fn choices(sections: &[Section], pending: Option<&str>, project: &str) -> Vec<Choice> {
    let current = picked(sections, pending).map(|section| section.id.as_str());
    sections
        .iter()
        .map(|section| Choice {
            id: Some(section.id.clone()),
            name: section.name.clone(),
            picked: current == Some(section.id.as_str()),
        })
        .chain(std::iter::once(Choice {
            id: None,
            name: project.to_string(),
            picked: current.is_none(),
        }))
        .collect()
}

#[cfg(test)]
#[path = "section_pick_tests.rs"]
mod tests;
