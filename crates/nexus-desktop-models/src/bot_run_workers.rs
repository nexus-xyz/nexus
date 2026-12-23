//! The worker sessions a conversation bot's History shows under the turn that started them. No view and no Gateway:
//! the History tab (`bots_history.rs` in the pages crate) draws a row for each [`WorkerRow`] and opens its session
//! read-only. A worker's end is a turn of its own (`worker_end`), which names the session and its title.

use nexus_client::bot_conversation::{TurnKind, TurnWorker};
use nexus_client::bot_sessions::{CardRole, RunCard};
use nexus_desktop_ui::i18n::tr;

/// A worker session, as a row under its turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerRow {
    pub session: String,
    /// Its title once its end came, else "Worker N" in the turn's order.
    pub label: String,
    /// Its end came: a `worker_end` turn on the page names it.
    pub done: bool,
}

/// The worker whose end `card`'s turn reports. None for any other card.
pub fn ended(card: &RunCard) -> Option<&TurnWorker> {
    let turn = card.turn.as_ref()?;
    (turn.kind == TurnKind::WorkerEnd).then_some(turn.worker.as_ref()?)
}

/// The rows under `card`: the workers it started, with what `shown` (the page's cards) says of their ends. A
/// `worker_end` turn whose worker no card on the page lists has that worker's row under itself, so the session still
/// opens from History: its starting turn is on another page, or Gateway did not list the worker on it.
pub fn worker_rows(card: &RunCard, shown: &[RunCard]) -> Vec<WorkerRow> {
    let end_of = |session: &str| {
        shown
            .iter()
            .filter_map(ended)
            .find(|worker| worker.session_id == session)
    };
    let mut rows: Vec<WorkerRow> = card
        .sessions
        .iter()
        .filter(|session| session.role == CardRole::Worker)
        .enumerate()
        .map(|(at, session)| {
            let end = end_of(&session.id);
            WorkerRow {
                session: session.id.clone(),
                label: end
                    .and_then(|end| end.title.clone())
                    .unwrap_or_else(|| format!("{} {}", tr("Worker"), at + 1)),
                done: end.is_some(),
            }
        })
        .collect();
    if let Some(worker) = ended(card) {
        let listed = shown.iter().any(|other| {
            other
                .sessions
                .iter()
                .any(|session| session.role == CardRole::Worker && session.id == worker.session_id)
        });
        if !listed {
            rows.push(WorkerRow {
                session: worker.session_id.clone(),
                label: worker.title.clone().unwrap_or_else(|| tr("Worker").to_string()),
                done: true,
            });
        }
    }
    rows
}

#[cfg(test)]
#[path = "bot_run_workers_tests.rs"]
mod tests;
