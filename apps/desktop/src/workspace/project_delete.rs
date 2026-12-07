//! Delete project, from the sidebar's project menu or the trash on an archived project's row. It asks first, in the
//! menu's place or the row's (`Sidebar::project_delete`). The project then leaves the list on its computer
//! (`wb_project_remove`): its sessions move to Archived, and its folder on disk stays. The question and the call are
//! drawn and made in `sidebar.rs`, with the project's other actions; its words and its notice are here.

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
