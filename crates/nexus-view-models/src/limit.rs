//! The bar over the composer when the person's plan stopped the last turn at its usage limit: what it says, and its two
//! buttons.
//!
//! [`limit_stop::text`] writes the words from [`LimitBar::stop`], in the person's time zone. [`CONTINUE_NOW`] sends
//! [`limit_stop::CONTINUE`] with `sendSessionMessage`, and leaves the composer's own text alone.

use nexus_protocol::rows::{SessionRow, SessionState};
use nexus_session_types::event::LimitStop;
use nexus_session_types::limit_stop;

use crate::row;

/// The label of the button that goes on at once. The bar always has it.
pub const CONTINUE_NOW: &str = "Continue now";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitBar {
    pub stop: LimitStop,
}

/// The other button: whether the session goes on by itself at the reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtReset {
    /// It does not yet.
    Continue,
    /// It does.
    TurnOff,
}

impl LimitBar {
    /// None while a turn runs, and in a session that takes no more messages.
    pub fn of(row: &SessionRow) -> Option<LimitBar> {
        if row.archived || matches!(row.state, SessionState::Stopped | SessionState::Failed) {
            return None;
        }
        let stop = limit_stop::shown(row::limit(row), row::status(row))?;
        Some(LimitBar { stop })
    }

    /// None when nobody knows the time of the reset.
    pub fn at_reset(self) -> Option<AtReset> {
        self.stop.resets_at?;
        Some(if self.stop.scheduled {
            AtReset::TurnOff
        } else {
            AtReset::Continue
        })
    }
}

impl AtReset {
    pub fn label(self) -> &'static str {
        match self {
            AtReset::Continue => "Continue at reset",
            AtReset::TurnOff => "Don't continue at reset",
        }
    }

    /// What a press sends as `continueAtReset`, with `updateSession`.
    pub fn sends(self) -> bool {
        self == AtReset::Continue
    }
}
