//! The project menu's Memory row: whether the project's agents share notes with your other projects
//! (`nexus_workbench::memory_sharing`). Separate from trusting the project's own settings. The row's reads and saves
//! sit next to the trust row's in `project_trust_menu.rs`; its state lives with the menu's trust reads
//! (`claude_trust::Asks::memory`).

use std::collections::{HashMap, HashSet};

use futures::channel::oneshot;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::Sharing;
use serde_json::Value;

use super::sidebar::menu_row_with_icon_color;

/// Each project's Memory choice as the menu last read it, the reads under way, and the saves.
#[derive(Default)]
pub(super) struct MemoryMenu {
    pub(super) read: HashMap<String, Sharing>,
    pub(super) menu_ids: Vec<String>,
    pub(super) answered: HashSet<String>,
    pub(super) reading: HashMap<String, Task<()>>,
    pub(super) saving: HashSet<String>,
}

pub(super) async fn sharing_reply(answer: oneshot::Receiver<Result<Value, String>>) -> Result<Sharing, String> {
    let value = answer.await.map_err(|_| "The answer was lost.".to_string())??;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub(super) const CHOICES: [(Sharing, &str, &str); 3] = [
    (Sharing::Shared, "project-memory-shared", "Memory: Shared"),
    (
        Sharing::Repository,
        "project-memory-repository",
        "Memory: This repository only",
    ),
    (Sharing::Off, "project-memory-off", "Memory: Off"),
];

pub(super) fn selected(choices: &[Sharing], sharing: Sharing) -> bool {
    !choices.is_empty() && choices.iter().all(|choice| *choice == sharing)
}

pub(super) fn memory_row(id: &'static str, label: SharedString, checked: bool, color: Hsla) -> Stateful<Div> {
    let icon = if checked { Lucide::Check } else { Lucide::Circle };
    menu_row_with_icon_color(id, icon, label, color).debug_selector(|| id.into())
}

#[cfg(test)]
mod tests {
    use super::{CHOICES, Sharing, selected};

    #[test]
    fn every_memory_choice_has_a_translation() {
        for (_, _, label) in CHOICES {
            for (code, _, _) in crate::i18n::LANGUAGES {
                assert!(crate::i18n::has_translation(code, label), "{code}: {label}");
            }
        }
    }

    #[test]
    fn all_modes_are_available_and_only_a_common_choice_is_marked() {
        assert_eq!(
            CHOICES.map(|(mode, _, _)| mode),
            [Sharing::Shared, Sharing::Repository, Sharing::Off]
        );
        assert!(selected(&[Sharing::Off], Sharing::Off));
        assert!(!selected(&[Sharing::Off, Sharing::Shared], Sharing::Off));
        assert!(!selected(&[], Sharing::Off));
    }
}
