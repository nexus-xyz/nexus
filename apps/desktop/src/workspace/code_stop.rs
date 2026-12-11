//! Stop on a Code session that runs on a server or a cloud machine (`runs.rs`, `wb_interrupt`). The stop goes through
//! the machine's relay, and a sleeping cloud machine wakes first, so the turn can end minutes after the press.
//!
//! Until the session's list says it no longer runs, the composer says "Stopping…" and a second press sends nothing. A
//! stop that the list does not confirm within `STOP_CONFIRM` says so, and Stop works again. A refused stop shows why,
//! and Stop works again at once. The marks and their rules are the Assistant cards' (`agent_children::Stops`).

use std::collections::HashSet;
use std::time::Instant;

use gpui_kit::{Context, SharedString};
use nexus_desktop_core::agent_children::{STOP_CONFIRM, StopMark};

use super::runs::Runs;
use super::{View, Workspace};
use crate::code::Status;

/// The composer's note while a stop is on its way.
pub(super) const STOPPING: &str = "Stopping…";
/// The composer's note when the session did not confirm a stop in time.
pub(super) const NOT_CONFIRMED: &str =
    "The session did not confirm the stop. It may still be running. Press Stop to try again.";

impl Workspace {
    /// Stop the open Code session's turn. On a server or a cloud machine, the composer says "Stopping…" until the
    /// session's list says the turn ended, or until `STOP_CONFIRM` passes.
    pub(super) fn stop_code_turn(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(runs) = self.runs(&id) else {
            return;
        };
        // This computer's runner stops the turn at once.
        if !matches!(runs, Runs::There(_)) {
            runs.interrupt(id);
            return;
        }
        let pressed = Instant::now();
        // A stop of this session already on its way: nothing is sent twice.
        if !self.code_state.stops.press(&id, pressed) {
            return;
        }
        let Some(answer) = runs.interrupt_answered(id.clone()) else {
            return;
        };
        let answered = id.clone();
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = answer
                    && this.code_state.stops.mark(&answered).is_some()
                {
                    this.code_state.stops.failed(&answered);
                    if matches!(&this.view, View::Code(view) if view.id == answered) {
                        this.composer.set_note(Some(error.into()), cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        let deadline = cx.background_executor().timer(STOP_CONFIRM);
        cx.spawn(async move |this, cx| {
            deadline.await;
            let _ = this.update(cx, |this, cx| {
                this.code_state.stops.expired(&id, pressed);
                this.show_code_stop(cx);
                cx.notify();
            });
        })
        .detach();
        self.show_code_stop(cx);
        cx.notify();
    }

    /// The session list landed: a stopped session's mark goes, and the composer shows the open session's stop.
    pub(super) fn settle_code_stops(&mut self, cx: &mut Context<Self>) {
        let running: HashSet<&str> = self
            .projects
            .iter()
            .flat_map(|project| &project.sessions)
            .filter(|session| session.status == Status::Running)
            .map(|session| session.id.as_str())
            .collect();
        self.code_state
            .stops
            .read_with(Instant::now(), |id| running.contains(id));
        self.show_code_stop(cx);
    }

    /// The composer's note for the open session's stop. With no stop, a note this file set goes, and any other stays.
    fn show_code_stop(&mut self, cx: &mut Context<Self>) {
        let mark = match &self.view {
            View::Code(view) => self.code_state.stops.mark(&view.id),
            _ => None,
        };
        let note: Option<SharedString> = match mark {
            Some(StopMark::Stopping { .. }) => Some(STOPPING.into()),
            Some(StopMark::Unconfirmed) => Some(NOT_CONFIRMED.into()),
            None => {
                let note = self.composer.state(cx).note.as_deref();
                if note != Some(STOPPING) && note != Some(NOT_CONFIRMED) {
                    return;
                }
                None
            }
        };
        self.composer.set_note(note, cx);
    }
}

#[cfg(test)]
#[path = "code_stop_tests.rs"]
mod tests;
