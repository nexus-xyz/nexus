//! The page that asks to restart the agent after "Allow subsessions" goes on: a running process gets its tools at its
//! start, so only a new one has the subsession tools.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::overlay::OverlaySlot as _;
use crate::code::{CodeSession, Status};
use crate::i18n::tr;
use crate::palette::Palette;

/// A restart now ends a turn before it is done, and drops the messages the agent has not read.
fn turn_runs(session: &CodeSession) -> bool {
    matches!(session.status, Status::Running | Status::NeedsYou)
}

/// The page's rows. `item` makes a menu row from its key and its label.
pub(super) fn rows(
    session: &CodeSession,
    item: impl Fn(&'static str, SharedString) -> Stateful<Div>,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Vec<AnyElement> {
    let line = |text: SharedString| div().px(px(8.)).py(px(6.)).child(text);
    let note = |text: SharedString| line(text).text_size(px(12.)).text_color(palette.muted);
    let later = |label: SharedString, cx: &mut Context<Workspace>| {
        item("restart-later", label).on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.overlay.close_session_menu();
            cx.notify();
        }))
    };
    if turn_runs(session) {
        return vec![
            line(tr("The agent gets the subsession tools when it restarts.").into()).into_any_element(),
            note(tr("A turn runs now. When it ends, type /restart.").into()).into_any_element(),
            later(tr("OK").into(), cx).into_any_element(),
        ];
    }
    let id = session.id.clone();
    let mut rows = vec![
        line(tr("Restart the agent to add the subsession tools?").into()).into_any_element(),
        note(tr("Your next message resumes the conversation in the new process.").into()).into_any_element(),
    ];
    if session.background_total > 0 {
        rows.push(note(tr("The commands it left running stop.").into()).into_any_element());
    }
    rows.push(later(tr("Later").into(), cx).into_any_element());
    rows.push(
        item("restart-agent", tr("Restart agent").into())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.restart_for_subsessions(&id, cx);
            }))
            .into_any_element(),
    );
    rows
}

impl Workspace {
    /// Restarts the agent between turns. It is not the person's Stop, which also halts the session's subsessions.
    fn restart_for_subsessions(&mut self, id: &str, cx: &mut Context<Self>) {
        // A turn may have started since the page was drawn: the page then says to wait.
        if self.session_by_id(id).is_some_and(turn_runs) {
            return cx.notify();
        }
        self.overlay.close_session_menu();
        match self.runs(id) {
            // It runs whether or not its answer is read; the transcript says that the agent restarted.
            Some(runs) => drop(runs.call("wb_stop", serde_json::json!({ "threadId": id, "restart": true }))),
            None => self.refuse_read_only(cx),
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "session_menu_restart_tests.rs"]
mod tests;
