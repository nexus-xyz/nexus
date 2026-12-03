//! The project menu's Memory row: whether the project's agents share notes with your other projects
//! (`nexus_workbench::memory_sharing`). Separate from trusting the project's own settings. The row's reads and saves
//! sit next to the trust row's in `project_trust_menu.rs`; its state lives with the menu's trust reads
//! (`claude_trust::Asks::memory`).
//!
//! One row, "Memory" with its value and a chevron, opens the choices in the menu's place, as the session menu's
//! Snooze and Keep awake do: each choice a radio with a line on what it does, the chosen one filled.

use std::collections::{HashMap, HashSet};

use futures::channel::oneshot;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::Sharing;
use serde_json::Value;

use crate::palette::Palette;

/// Each project's Memory choice as the menu last read it, the reads under way, the saves, and whether the menu shows
/// the choices.
#[derive(Default)]
pub(super) struct MemoryMenu {
    pub(super) read: HashMap<String, Sharing>,
    pub(super) menu_ids: Vec<String>,
    pub(super) answered: HashSet<String>,
    pub(super) reading: HashMap<String, Task<()>>,
    pub(super) saving: HashSet<String>,
    /// The open project menu shows the Memory choices in place of its rows.
    pub(super) page: bool,
}

pub(super) async fn sharing_reply(answer: oneshot::Receiver<Result<Value, String>>) -> Result<Sharing, String> {
    let value = answer.await.map_err(|_| "The answer was lost.".to_string())??;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// The choices, least reach first: the choice, its row's selector, its label and what it does.
pub(super) const CHOICES: [(Sharing, &str, &str, &str); 3] = [
    (
        Sharing::Off,
        "project-memory-off",
        "Off",
        "Agents don't use shared memory.",
    ),
    (
        Sharing::Repository,
        "project-memory-repository",
        "This repository only",
        "Agents save and read only this repository's notes.",
    ),
    (
        Sharing::Shared,
        "project-memory-shared",
        "Shared",
        "Agents save and read notes across all your projects.",
    ),
];

pub(super) fn selected(choices: &[Sharing], sharing: Sharing) -> bool {
    !choices.is_empty() && choices.iter().all(|choice| *choice == sharing)
}

/// The Memory row's value, short so the menu stays narrow: the common choice, "Mixed" when the copies differ, None
/// before any answer.
pub(super) fn value_label(choices: &[Sharing]) -> Option<&'static str> {
    let first = *choices.first()?;
    if choices.iter().any(|choice| *choice != first) {
        return Some("Mixed");
    }
    Some(match first {
        Sharing::Off => "Off",
        Sharing::Repository => "This repo",
        Sharing::Shared => "Shared",
    })
}

/// A choice's radio: a ring, filled with a dot when chosen.
pub(super) fn radio(on: bool, palette: Palette) -> Div {
    div()
        .flex_none()
        .size(px(14.))
        .rounded_full()
        .border(px(1.5))
        .border_color(if on { palette.foreground } else { palette.icon })
        .flex()
        .items_center()
        .justify_center()
        .when(on, |ring| {
            ring.child(div().size(px(6.)).rounded_full().bg(palette.foreground))
        })
}

#[cfg(test)]
mod tests {
    use super::{CHOICES, Sharing, selected, value_label};

    #[test]
    fn every_memory_label_has_a_translation() {
        let labels = CHOICES
            .iter()
            .flat_map(|(_, _, label, detail)| [*label, *detail])
            .chain(["Memory", "Mixed", "This repo"]);
        for label in labels {
            for (code, _, _) in crate::i18n::LANGUAGES {
                assert!(crate::i18n::has_translation(code, label), "{code}: {label}");
            }
        }
    }

    #[test]
    fn all_modes_are_available_and_only_a_common_choice_is_marked() {
        assert!(selected(&[Sharing::Off], Sharing::Off));
        assert!(!selected(&[Sharing::Off, Sharing::Shared], Sharing::Off));
        assert!(!selected(&[], Sharing::Off));
    }

    #[test]
    fn the_row_names_the_common_choice_or_says_mixed() {
        assert_eq!(value_label(&[]), None);
        assert_eq!(value_label(&[Sharing::Shared, Sharing::Shared]), Some("Shared"));
        assert_eq!(value_label(&[Sharing::Repository]), Some("This repo"));
        assert_eq!(value_label(&[Sharing::Off, Sharing::Shared]), Some("Mixed"));
    }
}
