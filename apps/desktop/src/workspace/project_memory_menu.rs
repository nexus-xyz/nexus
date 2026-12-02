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
    pub(super) reading: HashMap<String, Task<()>>,
    pub(super) saving: HashSet<String>,
}

pub(super) async fn sharing_reply(answer: oneshot::Receiver<Result<Value, String>>) -> Result<Sharing, String> {
    let value = answer.await.map_err(|_| "The answer was lost.".to_string())??;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// The row's action for the projects' choices: keep to the repository while any of them shares.
pub(super) fn memory_action(choices: impl IntoIterator<Item = Sharing>) -> Option<(Sharing, &'static str)> {
    let mut choices = choices.into_iter().peekable();
    choices.peek()?;
    if choices.any(|sharing| sharing == Sharing::Shared) {
        Some((Sharing::Repository, "Memory: keep to this repository"))
    } else {
        Some((Sharing::Shared, "Memory: share across projects"))
    }
}

pub(super) fn memory_row(label: SharedString, color: Hsla) -> Stateful<Div> {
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
