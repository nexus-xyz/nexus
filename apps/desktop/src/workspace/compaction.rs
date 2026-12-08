//! A code session's compaction (`/compact`) and the notice for one that failed.
//!
//! States, per session: `Idle -> Compacting` (the command was sent), `Compacting -> Idle` (it worked) or
//! `Compacting -> Failed` (the runtime refused it). `Failed -> Compacting` is Try again, which sends the same
//! instructions. `Failed -> Idle` is a new message or Dismiss. A session with no entry is `Idle`.

use std::collections::HashMap;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::*;

use super::{View, Workspace};
use crate::setup::{Fix, SetupLine, Tone};

/// The notice's first sentence.
pub(crate) const FAILED: &str = "Couldn't compact the conversation.";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) enum State {
    #[default]
    Idle,
    Compacting {
        instructions: Option<String>,
    },
    Failed {
        instructions: Option<String>,
        /// The runtime's own words, when it gave any.
        detail: Option<String>,
    },
}

/// Every session's state, by thread id.
#[derive(Default)]
pub(super) struct Compactions(HashMap<String, State>);

impl Compactions {
    pub fn state(&self, id: &str) -> State {
        self.0.get(id).cloned().unwrap_or_default()
    }

    /// `Idle` or `Failed` to `Compacting`. False while one is running: the command must not go out twice.
    pub fn begin(&mut self, id: &str, instructions: Option<String>) -> bool {
        match self.state(id) {
            State::Compacting { .. } => false,
            State::Idle | State::Failed { .. } => {
                self.0.insert(id.into(), State::Compacting { instructions });
                true
            }
        }
    }

    /// The runtime's answer: `Compacting` to `Idle` or `Failed`. Any other state has no command to answer.
    pub fn finish(&mut self, id: &str, result: Result<(), String>) {
        match self.state(id) {
            State::Compacting { instructions } => {
                self.0.remove(id);
                if let Err(error) = result {
                    let detail = Some(error.trim().to_string()).filter(|text| !text.is_empty());
                    self.0.insert(id.into(), State::Failed { instructions, detail });
                }
            }
            State::Idle | State::Failed { .. } => {}
        }
    }

    /// `Failed` to `Idle`: a new message, or Dismiss. A running compaction stays.
    pub fn clear(&mut self, id: &str) {
        match self.state(id) {
            State::Failed { .. } => {
                self.0.remove(id);
            }
            State::Idle | State::Compacting { .. } => {}
        }
    }

    /// The instructions Try again sends, while the session is `Failed`.
    pub fn retry_with(&self, id: &str) -> Option<Option<String>> {
        match self.state(id) {
            State::Failed { instructions, .. } => Some(instructions),
            State::Idle | State::Compacting { .. } => None,
        }
    }
}

/// The notice: what failed, the runtime's words dimmed after it, Try again and Dismiss.
/// The Assistant's has no Dismiss: the server keeps its flag until a message or a compaction clears it.
pub(crate) fn failed_line(detail: Option<&str>, retry: Fix, dismiss: Option<Fix>) -> SetupLine {
    let mut line = SetupLine::new("compaction-failed", Lucide::X, FAILED)
        .tone(Tone::Failed)
        .fix("Try again", retry);
    if let Some(dismiss) = dismiss {
        line = line.fix("Dismiss", dismiss);
    }
    match detail {
        Some(detail) => line.why(detail.to_string()),
        None => line,
    }
}

impl Workspace {
    /// The open session's failed-compaction notice, for the end of its transcript.
    pub(super) fn compaction_failed_line(&self, cx: &mut Context<Self>) -> Option<SetupLine> {
        let View::Code(view) = &self.view else { return None };
        let State::Failed { detail, .. } = self.compactions.state(&view.id) else {
            return None;
        };
        let (again, away) = (cx.entity().downgrade(), cx.entity().downgrade());
        let (id, gone) = (view.id.clone(), view.id.clone());
        let retry = Fix::act(move |_, cx| {
            let sent = again.update(cx, |this, cx| this.retry_compaction(&id, cx));
            if let Err(error) = sent {
                eprintln!("nexus-desktop-gpui: compact again: {error}");
            }
        });
        let dismiss = Fix::act(move |_, cx| {
            let done = away.update(cx, |this, cx| {
                this.compactions.clear(&gone);
                cx.notify();
            });
            if let Err(error) = done {
                eprintln!("nexus-desktop-gpui: dismiss the compaction notice: {error}");
            }
        });
        Some(failed_line(detail.as_deref(), retry, Some(dismiss)))
    }

    /// Try again: the same instructions, once. Nothing goes out while a compaction runs.
    fn retry_compaction(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(instructions) = self.compactions.retry_with(id) {
            self.session_command(super::slash::Action::Compact, instructions, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn said(text: &str) -> Option<String> {
        Some(text.into())
    }

    #[test]
    fn idle_to_compacting() {
        let mut all = Compactions::default();
        assert_eq!(all.state("a"), State::Idle);
        assert!(all.begin("a", said("keep the design")));
        assert_eq!(
            all.state("a"),
            State::Compacting {
                instructions: said("keep the design")
            }
        );
        assert_eq!(all.state("b"), State::Idle, "another session is untouched");
    }

    #[test]
    fn compacting_to_idle_on_success() {
        let mut all = Compactions::default();
        all.begin("a", None);
        all.finish("a", Ok(()));
        assert_eq!(all.state("a"), State::Idle);
    }

    #[test]
    fn compacting_to_failed_keeps_the_instructions_and_the_error() {
        let mut all = Compactions::default();
        all.begin("a", said("x"));
        all.finish("a", Err(" The agent refused. ".into()));
        assert_eq!(
            all.state("a"),
            State::Failed {
                instructions: said("x"),
                detail: said("The agent refused.")
            }
        );
        all.begin("b", None);
        all.finish("b", Err("  ".into()));
        assert_eq!(
            all.state("b"),
            State::Failed {
                instructions: None,
                detail: None
            }
        );
    }

    #[test]
    fn try_again_resends_the_same_instructions_once() {
        let mut all = Compactions::default();
        all.begin("a", said("x"));
        all.finish("a", Err("no".into()));
        assert_eq!(all.retry_with("a"), Some(said("x")));
        assert!(all.begin("a", said("x")));
        assert_eq!(
            all.state("a"),
            State::Compacting {
                instructions: said("x")
            }
        );
        // While it runs: no second send, and no Try again to offer.
        assert!(!all.begin("a", said("x")));
        assert_eq!(all.retry_with("a"), None);
    }

    #[test]
    fn a_new_message_or_dismiss_returns_failed_to_idle() {
        let mut all = Compactions::default();
        all.begin("a", None);
        all.finish("a", Err("no".into()));
        // A new message and Dismiss are both `clear`.
        all.clear("a");
        assert_eq!(all.state("a"), State::Idle);
        assert_eq!(all.retry_with("a"), None);
    }

    #[test]
    fn clear_leaves_a_running_compaction_and_a_stale_answer_changes_nothing() {
        let mut all = Compactions::default();
        all.begin("a", None);
        all.clear("a");
        assert_eq!(all.state("a"), State::Compacting { instructions: None });
        all.finish("b", Err("late".into()));
        assert_eq!(all.state("b"), State::Idle);
    }

    #[test]
    fn the_notice_names_the_failure_and_dims_the_runtime_text() {
        let line = failed_line(said("boom").as_deref(), Fix::act(|_, _| {}), Some(Fix::act(|_, _| {})));
        assert_eq!(line.key().as_ref(), "compaction-failed");
    }
}
