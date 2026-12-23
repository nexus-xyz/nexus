//! A session's turns as `nexus sessions show` and the outside tools give them: each prompt, the agent's last answer and
//! how the turn ended. Desktop reads them for its own sessions and the CLI for cloud sessions, by the same rules.

use crate::event::{TurnStatus, WbEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownTurn {
    pub prompt: String,
    /// The agent's last top-level text so far.
    pub answer: String,
    /// `running`, `approval` while it waits for the person, then `completed`, `interrupted` or `error`.
    pub status: &'static str,
    pub error: Option<String>,
}

/// The turns in `events`, oldest first. Events before the first message in them belong to no turn here.
pub fn collect<'a>(events: impl IntoIterator<Item = &'a WbEvent>) -> Vec<ShownTurn> {
    let mut turns: Vec<ShownTurn> = Vec::new();
    for event in events {
        match event {
            WbEvent::User { text, .. } => turns.push(ShownTurn {
                prompt: text.clone(),
                answer: String::new(),
                status: "running",
                error: None,
            }),
            WbEvent::Text { text, parent: None, .. } => {
                if let Some(turn) = turns.last_mut() {
                    turn.answer.clone_from(text);
                }
            }
            WbEvent::Approval { parent: None, .. } => {
                if let Some(turn) = turns.last_mut() {
                    turn.status = "approval";
                }
            }
            WbEvent::ApprovalResolved { .. } => {
                if let Some(turn) = turns.last_mut().filter(|turn| turn.status == "approval") {
                    turn.status = "running";
                }
            }
            WbEvent::TurnEnd { status, error, .. } => {
                if let Some(turn) = turns.last_mut() {
                    turn.status = match status {
                        TurnStatus::Completed => "completed",
                        TurnStatus::Interrupted => "interrupted",
                        TurnStatus::Error => "error",
                    };
                    turn.error.clone_from(error);
                }
            }
            _ => {}
        }
    }
    turns
}
