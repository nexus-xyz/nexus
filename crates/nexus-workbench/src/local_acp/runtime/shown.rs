//! What an app sees of a running process beside its log: the messages that wait and the text that streams.
//!
//! Every event of the process goes through [`Shown::saw`] while the store is held. A reader holds the store too, so what
//! it reads here fits the log it reads.

use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
};

use uuid::Uuid;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::event::WbEvent;
use crate::{
    Result,
    session_marks::Marks,
    stream_snapshot::{self, Partial},
};

/// A message on its way to the agent, with the id its turn will have.
#[derive(Clone, Debug)]
pub(crate) struct Waits {
    pub(crate) turn: String,
    pub(crate) text: String,
}

/// A message that the process took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    /// The id its turn has, or will have.
    pub turn: String,
    /// Its place behind the running turn, from 1. None: it starts now.
    pub position: Option<usize>,
}

#[derive(Default)]
struct Line {
    /// A turn runs.
    works: bool,
    /// The process ended, and gave its session back.
    over: bool,
    messages: VecDeque<Waits>,
    /// The turn that a stop reached before it started.
    stopped: Option<String>,
}

#[derive(Default)]
pub(super) struct Shown {
    line: Mutex<Line>,
    partial: Mutex<Partial>,
    marks: Mutex<Marks>,
}

impl Shown {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn partial(&self) -> MutexGuard<'_, Partial> {
        self.partial.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn marks(&self) -> MutexGuard<'_, Marks> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lines `text` up with `send`. Its turn cannot start before it is in the line.
    pub(super) fn admit(&self, text: String, send: impl FnOnce(Waits) -> Result<()>) -> Result<Admitted> {
        let mut line = self.line();
        let turn = Uuid::new_v4().to_string();
        let message = Waits {
            turn: turn.clone(),
            text,
        };
        send(message.clone())?;
        line.messages.push_back(message);
        let position = line.messages.len() - usize::from(!line.works);
        Ok(Admitted {
            turn,
            position: (position > 0).then_some(position),
        })
    }

    /// The messages that wait behind the running turn, the next one first.
    pub(crate) fn queue(&self) -> Vec<Waits> {
        let line = self.line();
        // With no turn, the first is about to start.
        line.messages.iter().skip(usize::from(!line.works)).cloned().collect()
    }

    /// A stop. With no turn, it is for the message that is about to start: true, and its turn ends as it starts.
    pub(super) fn stop_next(&self) -> bool {
        let mut line = self.line();
        let next = line.messages.front().filter(|_| !line.works);
        let Some(next) = next.map(|message| message.turn.clone()) else {
            return false;
        };
        line.stopped = Some(next);
        true
    }

    /// Whether the message of turn `turn` still waits.
    pub(crate) fn waits(&self, turn: &str) -> bool {
        self.line().messages.iter().any(|message| message.turn == turn)
    }

    /// Whether a turn runs, or a message waits for one.
    pub(super) fn works(&self) -> bool {
        let line = self.line();
        line.works || !line.messages.is_empty()
    }

    pub(super) fn is_over(&self) -> bool {
        self.line().over
    }

    /// The text that streams now.
    pub(crate) fn texts(&self) -> Vec<stream_snapshot::Message> {
        self.partial().messages()
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Shown {
    /// The log got `event` as its event `seq`.
    pub(super) fn saw(&self, seq: i64, at: i64, event: &WbEvent) {
        match event {
            WbEvent::TurnStart { turn_id } => {
                let mut line = self.line();
                line.works = true;
                line.messages.retain(|message| message.turn != *turn_id);
            }
            WbEvent::TurnEnd { .. } => self.line().works = false,
            _ => {}
        }
        self.partial().event(event);
        self.marks().event(seq, at, event);
    }

    /// Whether a stop came for turn `turn` before it started.
    pub(super) fn is_stopped(&self, turn: &str) -> bool {
        self.line().stopped.take_if(|stopped| stopped == turn).is_some()
    }

    /// The whole text so far of a message that streams.
    pub(super) fn streams(&self, id: &str, parent: Option<&str>, text: &str) {
        self.partial().delta(id, parent, text);
    }

    /// The process ended. The agent never gets the messages that wait.
    pub(super) fn ends(&self) {
        *self.line() = Line {
            over: true,
            ..Line::default()
        };
        *self.partial() = Partial::default();
        *self.marks() = Marks::default();
    }
}
