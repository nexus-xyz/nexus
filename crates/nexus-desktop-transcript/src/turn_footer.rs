//! The end of a turn on the session page: the agent's mark and how it ended, and on hover its time, its model, cost and
//! length, and its actions.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::format;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::event::{SessionAgent, TurnStatus};

use crate::rows::Click;
use crate::{answer_footer, message_actions, read};

/// The gap between a turn footer's parts.
const TURN_GAP: f32 = 8.;

/// What a turn's footer shows: how and when the turn ended, and its answer's text for Copy.
pub struct TurnFooter {
    pub seq: i64,
    /// When the turn ended (ms since 1970); 0 when the log has no time, and then no time shows.
    pub at: i64,
    pub status: TurnStatus,
    pub duration_ms: u64,
    pub cost_usd: Option<f64>,
    pub tokens: u64,
    pub model: Option<String>,
    pub agent: Option<SessionAgent>,
    pub reverted: bool,
    pub answer: Option<String>,
}

/// How the footer shows now.
pub struct Look {
    /// The pointer is on the turn, or something keeps its footer: the time, the words and the actions show.
    pub shown: bool,
    /// Copy was just clicked.
    pub copied: bool,
    pub frame: Option<message_actions::Frame>,
    /// Whether the turn's cost shows. On the person's own plan the figure is only an estimate.
    pub cost: bool,
    /// Whose mark it wears.
    pub agent: Option<SessionAgent>,
}

/// A turn's footer. `actions` go before Copy, which shows when the turn has an answer.
pub fn turn_footer(turn: &TurnFooter, look: Look, actions: Vec<AnyElement>, palette: Palette, copy: impl Click) -> Div {
    let Look {
        shown,
        copied,
        frame,
        cost,
        agent,
    } = look;
    let seq = turn.seq;
    let answered = turn.answer.as_ref().is_some_and(|text| !text.trim().is_empty());
    let copy = answered.then(|| {
        answer_footer::hover_button(
            ("turn-copy", seq as u64),
            if copied { Lucide::Check } else { Lucide::Copy },
            if copied { "Copied" } else { "Copy" },
            palette,
        )
        .on_click(copy)
    });
    let ended = match turn.status {
        TurnStatus::Interrupted => Some("Stopped"),
        TurnStatus::Error => Some("Failed"),
        TurnStatus::Completed => None,
    };
    let name = turn.model.as_deref().map(read::model_label);
    let about = [
        Some(answer_footer::words(
            name.as_deref(),
            turn.cost_usd.filter(|_| cost),
            None,
        ))
        .filter(|words| !words.is_empty()),
        (turn.duration_ms > 0).then(|| format!("Worked for {}", format::duration_precise(turn.duration_ms))),
        (turn.tokens > 0).then(|| format!("{} tokens", format::compact(turn.tokens))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    // Hidden, the time takes no room, so "Stopped" or "Failed" starts at the answer's edge. On hover it widens
    // in and the words slide right to make room. The slot carries its own gap and gives back the row's.
    let time = (turn.at > 0).then(|| {
        let time = div()
            .id(("turn-time", seq as u64))
            .flex_none()
            .pr(px(TURN_GAP))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(palette.faint)
            .whitespace_nowrap()
            .child(read::message_time(turn.at, read::now_ms()));
        div().flex_none().ml(px(-TURN_GAP)).child(motion::reveal_width(
            ("turn-time-slot", seq as u64),
            shown,
            Some(message_actions::fade("turn-time-fade", time, frame)),
        ))
    });
    h_flex()
        .w_full()
        .h(px(28.))
        .gap(px(TURN_GAP))
        .when(turn.reverted, |row| row.opacity(0.5))
        .children(time)
        .child(answer_footer::line(
            ("turn-line", seq as u64),
            ended.map(str::to_string).unwrap_or_default(),
            (!about.is_empty()).then(|| about.into()),
            agent,
            turn.status == TurnStatus::Error,
            frame,
            palette,
        ))
        .child(div().flex_1())
        .child(message_actions::fade(
            "turn-actions-fade",
            h_flex().flex_none().gap(px(2.)).children(actions).children(copy),
            frame,
        ))
}
