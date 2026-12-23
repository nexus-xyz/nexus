//! The morning brief at the top of the Assistant's thread (brand v5 A1·A, "Writes first"; Nexus UI's `agent-brief.tsx`).
//! It is the brief Slack's DM got that morning (`GET /agent/brief/today`): the greeting in one of Nexus's bubbles, then
//! up to three lines in a second with the tail, and the clock under it.
//!
//! The read is quiet: while the agent API has the brief off, with none today, or on any failure, the thread shows what
//! it showed before. The page reads it when it opens, and again when the person comes back after an hour away.

use std::time::Duration;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use nexus_assistant::agent_brief::{self as words, Brief};
use nexus_assistant::pane::Call;
use nexus_desktop_settings::kit as ui;
use nexus_desktop_ui::palette::Palette;
use web_time::Instant;

use crate::thread::{bubble, from_nexus, quiet_ink};
use crate::thread_composer::Composes;

/// The brief is read again when the person comes back to the page after this long.
const READ_AGAIN: Duration = Duration::from_secs(60 * 60);
/// The brief's avatar keeps its own turn, apart from the thread's entries.
const AVATAR_ID: usize = 1_000_000;

/// The brief's read: what shows, the call in flight, and when it was last asked.
#[derive(Default)]
pub struct BriefState {
    pub shown: Option<Brief>,
    read_at: Option<Instant>,
    _read: Option<Task<()>>,
}

/// A page that opens its thread with the brief.
pub trait Briefed: Composes {
    fn brief_state(&mut self) -> &mut BriefState;

    /// Ask for today's brief. Its answer replaces the one shown: off, none today or a failure shows none, as the web.
    fn read_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.answer_of(Call::Brief, window, cx, |page, reply, _, _| {
            page.brief_state().shown = words::brief_to_show(reply.status, reply.body.as_ref());
        });
        let state = self.brief_state();
        state.read_at = Some(Instant::now());
        state._read = Some(read);
    }

    /// The person came back: read the brief again once it is an hour old, so a new morning shows its own.
    fn brief_on_return(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.brief_state().read_at.is_some_and(|at| at.elapsed() >= READ_AGAIN) {
            self.read_brief(window, cx);
        }
    }
}

/// An ISO 8601 time on this computer's clock: `07:58`.
fn clock(at: &str) -> Option<String> {
    let at = chrono::DateTime::parse_from_rfc3339(at).ok()?;
    Some(at.with_timezone(&chrono::Local).format("%H:%M").to_string())
}

/// The brief's row (A1·A): Nexus's avatar beside the greeting's bubble and the body's, and the clock.
pub fn row(brief: &Brief, palette: Palette) -> Div {
    let has_body = !brief.lines.is_empty();
    let head = bubble(palette, !has_body).child(brief.head.clone());
    let body =
        has_body.then(|| bubble(palette, true).child(v_flex().gap(px(6.)).children(brief.lines.iter().cloned())));
    let time = clock(&brief.at).map(|at| {
        div()
            .pl(px(4.))
            .font_family(ui::MONO)
            .text_size(px(11.))
            .text_color(quiet_ink(palette))
            .child(at)
    });
    let column = v_flex()
        .flex_1()
        .min_w(px(0.))
        .items_start()
        .gap(px(4.))
        .child(head)
        .children(body)
        .children(time);
    from_nexus(AVATAR_ID, false, column, palette)
}
