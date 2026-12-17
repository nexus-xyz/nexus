//! A message sent to the open Code session shows at once, before the session logs it. The workbench can wait seconds
//! before it writes the message to the log: for the session's earlier sends, its attachments, a stopping agent or the
//! checkpoints of its subsessions. Meanwhile the message draws in the transcript where it will land, and the now line
//! under it says "Sending…" with its clock running from the send, or names the step the workbench says the message
//! waits on (`wb:send_step`). When the log has the message, the logged row takes
//! its place; when the turn begins, the same line goes on as the agent's (`render_working`). A refused message goes
//! back to the composer (`CodeEvent::Unsent`).
//!
//! The messages on their way are the ones `cloud_outgoing.rs` keeps for every send. While a cloud machine wakes for
//! them they wait in the queue over the composer instead (`render_code_on_queue`). While a turn runs, a message joins
//! it or waits behind it, and the queue shows it there once logged: no bubble, and the line already speaks.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ElementId, px};
use nexus_desktop_sessions::now_line::send_step_words;
use nexus_workbench::send_step::Step;

use super::artifact_chip_menu::ArtifactActions;
use super::code_view::user_prompt;
use super::sent_files::OpenFile;
use crate::motion;
use crate::palette::Palette;

/// What the now line says while a message is on its way to the session and waits on nothing the workbench named.
const SENDING: &str = "Sending…";

/// What the now line says while a message is on its way: the step it waits on (`wb:send_step`), else "Sending…".
pub(super) fn words(step: Option<&Step>) -> String {
    step.map_or_else(|| SENDING.to_string(), send_step_words)
}

/// Whether the session's messages on their way draw in its transcript: not while a cloud machine wakes for them (the
/// queue shows them), nor while a turn runs (the message joins it or queues behind it).
pub(super) fn in_transcript(delivering: bool, running: bool) -> bool {
    !delivering && !running
}

/// Session `session`'s messages that its log does not show yet, as the person's own messages at its end, each
/// arriving as a sent message does.
pub(super) fn render(
    session: &str,
    unseen: Vec<&str>,
    palette: Palette,
    actions: impl Fn() -> ArtifactActions,
    opener: impl Fn() -> OpenFile,
) -> Vec<AnyElement> {
    unseen
        .into_iter()
        .enumerate()
        .map(|(ix, text)| {
            let message = v_flex()
                .w_full()
                .gap(px(4.))
                .debug_selector(move || format!("pending-send-{ix}"))
                .child(user_prompt(
                    text.to_string(),
                    Vec::new(),
                    None,
                    palette,
                    Some(actions()),
                    Some(opener()),
                ));
            let id = ElementId::Name(format!("pending-send-{session}-{ix}").into());
            motion::arrive(message, id, 12.).into_any_element()
        })
        .collect()
}

#[cfg(test)]
#[path = "pending_sends_tests.rs"]
mod tests;
