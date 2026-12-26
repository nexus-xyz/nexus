//! The questions before a cloud machine goes that may hold work on no remote (`cloud_view.rs`, `end_cloud`): it has
//! commits on no remote, or it could not be checked without waking it. One archive can end several cloud sessions, as
//! "Archive with subsessions" or a sidebar selection does: each such machine gets a question, at most one per machine.
//! The ones that end the same way are answered together, oldest first.

use gpui_kit::SharedString;

use crate::cloud::words::{self, End};

/// "Archive anyway" or "Delete anyway", and what it asks about.
pub(super) struct Question {
    pub(super) machine: String,
    pub(super) end: End,
    pub(super) text: SharedString,
    /// It has commits on no remote. Otherwise it could not be checked.
    pub(super) unpushed: bool,
}

/// What the question shown now asks: about one machine, or several that end the same way.
pub(super) struct Shown {
    pub(super) text: SharedString,
    pub(super) end: End,
    /// The machines its "anyway" ends, oldest first.
    pub(super) machines: Vec<String>,
}

/// The questions still waiting for an answer, at most one per machine.
#[derive(Default)]
pub(super) struct Questions(Vec<Question>);

impl Questions {
    /// Ask `question` after the ones already waiting. A new question about the same machine takes its old one's place.
    pub(super) fn ask(&mut self, question: Question) {
        match self.0.iter_mut().find(|waiting| waiting.machine == question.machine) {
            Some(waiting) => *waiting = question,
            None => self.0.push(question),
        }
    }

    /// Machine `machine` needs no question now: it is ending again, or the person kept it.
    pub(super) fn answered(&mut self, machine: &str) {
        self.0.retain(|waiting| waiting.machine != machine);
    }

    /// The question to show now: the oldest, with every other that ends the same way.
    pub(super) fn shown(&self) -> Option<Shown> {
        let first = self.0.first()?;
        let same: Vec<&Question> = self.0.iter().filter(|question| question.end == first.end).collect();
        let text = match same.len() {
            1 => first.text.clone(),
            count => {
                let unpushed = same.iter().filter(|question| question.unpushed).count();
                words::many_unsure_text(count, unpushed, first.end).into()
            }
        };
        Some(Shown {
            text,
            end: first.end,
            machines: same.iter().map(|question| question.machine.clone()).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(machine: &str, unpushed: bool) -> Question {
        Question {
            machine: machine.into(),
            end: End::Archive,
            text: format!("{machine} may hold work on no remote.").into(),
            unpushed,
        }
    }

    fn machines(questions: &Questions) -> Vec<String> {
        questions.shown().map(|shown| shown.machines).unwrap_or_default()
    }

    #[test]
    fn archiving_several_unsure_cloud_sessions_asks_once_for_all() {
        let mut questions = Questions::default();
        questions.ask(question("cm_parent", true));
        questions.ask(question("cm_child", false));
        questions.ask(question("cm_other", false));
        let shown = questions.shown().expect("a question");
        assert_eq!(shown.machines, ["cm_parent", "cm_child", "cm_other"]);
        assert!(shown.text.contains("3 cloud sessions"), "{}", shown.text);
        assert!(shown.text.contains("1 has commits"), "{}", shown.text);
        assert!(shown.text.contains("2 couldn\u{2019}t be checked"), "{}", shown.text);
        for machine in ["cm_parent", "cm_child", "cm_other"] {
            questions.answered(machine);
        }
        assert!(questions.shown().is_none());
    }

    #[test]
    fn one_unsure_session_shows_its_own_question() {
        let mut questions = Questions::default();
        questions.ask(question("cm_a", false));
        let shown = questions.shown().expect("a question");
        assert_eq!(shown.text.as_ref(), "cm_a may hold work on no remote.");
    }

    #[test]
    fn asking_again_about_one_machine_keeps_its_place_and_one_question() {
        let mut questions = Questions::default();
        questions.ask(question("cm_a", true));
        questions.ask(question("cm_b", true));
        questions.ask(Question {
            end: End::Delete,
            ..question("cm_a", true)
        });
        let shown = questions.shown().expect("a question");
        // A delete and an archive are not answered together.
        assert_eq!(shown.machines, ["cm_a"]);
        assert!(matches!(shown.end, End::Delete));
        questions.answered("cm_a");
        assert_eq!(machines(&questions), ["cm_b"]);
    }

    #[test]
    fn the_tree_tip_promises_undo_only_where_it_exists() {
        let tip = super::super::archive::ARCHIVE_TREE_TIP;
        assert!(!tip.contains("Undo brings them all back"), "{tip}");
        assert!(
            tip.contains("Cloud sessions lose their machine and their conversation"),
            "{tip}"
        );
    }
}
