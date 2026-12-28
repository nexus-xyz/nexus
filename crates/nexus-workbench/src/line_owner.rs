//! Who sends the messages lined up for the agent (`LiveState::unsent`).
//!
//! A line has one owner at a time. [`Line::claim`] makes one, `Workbench::send_lined_up` uses it up or gives it to the
//! task that waits for the last turn's checkpoint. A Stop can empty the line while that task waits. The next message
//! then makes a new owner, and the task finds on waking that the line is no longer its own.

use crate::Result;

/// The right to send the line. Neither `Clone` nor `Copy`: whoever passes it on has it no more.
#[derive(Debug)]
#[must_use = "a line that its owner does not send stays unsent"]
pub(crate) struct LineOwner(u64);

#[derive(Default)]
pub(crate) struct Line {
    owner: Option<u64>,
    /// How many owners there were: no two have the same number.
    owners: u64,
    /// A message left the line and its owner still works on what the driver answered. The next one waits for that.
    pub(crate) handing_over: bool,
    /// The message waiting for the checkpoint (`LiveState::releasing`) was queued behind the turn that just ended: the
    /// person's Interrupt now was meant for that turn, and spares it (`Workbench::stop_turn`).
    pub(crate) release_queued: bool,
}

impl Line {
    /// The new owner, for a message just put in line, `empty` before it. None while another one sends the line.
    pub(crate) fn claim(&mut self, empty: bool) -> Option<LineOwner> {
        if self.owner.is_some() && (!empty || self.handing_over) {
            return None;
        }
        self.owners += 1;
        self.owner = Some(self.owners);
        Some(LineOwner(self.owners))
    }

    pub(crate) fn is_owned_by(&self, owner: &LineOwner) -> bool {
        self.owner == Some(owner.0)
    }

    /// `owner` sends nothing more. What is still in line goes with the next message, or `finish` keeps it.
    pub(crate) fn leave(&mut self, owner: LineOwner) {
        if self.is_owned_by(&owner) {
            self.owner = None;
            self.handing_over = false;
        }
    }
}

/// What became of the first message in line (`Workbench::say`).
pub(crate) enum HandOver {
    /// It left the line.
    Given(Result<()>),
    /// It is still first in line.
    Stays(Result<()>),
}

#[cfg(test)]
impl crate::Live {
    /// The line's owner, for a test that lines a message up and sends it in two steps.
    pub(crate) fn line_owner(&self) -> LineOwner {
        LineOwner(self.state().line.owners)
    }
}
