//! A session's running cost in USD, while its agent process runs.
//!
//! Three amounts make it up:
//! - the base: what the session cost before this process, from its stored summary;
//! - the confirmed cost: this process's finished turns, and the calls it made between turns;
//! - the estimate: the calls priced at list price since the last finished turn.
//!
//! The end of a turn settles the estimate. Claude Code reports `total_cost_usd`, its own total for the process.
//! When the agent reports a total, the confirmed cost becomes the larger of that total and the confirmed cost
//! already there. A lower figure never takes back cost that is already settled. Agents that report no total, such as
//! Codex and the ACP agents, keep the estimate as the turn's cost.
//!
//! The running total can go down when a turn ends: the estimate can price a turn above the agent's own figure.

/// A session's running cost: settled turns plus the estimate of the open one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CostLedger {
    base: f64,
    confirmed: f64,
    estimate: f64,
}

impl CostLedger {
    /// A ledger for a process on a session that cost `base` before it started.
    pub(crate) fn new(base: f64) -> Self {
        Self {
            base,
            confirmed: 0.0,
            estimate: 0.0,
        }
    }

    /// Adds one priced call. A call in a turn waits for the turn's end, which can replace it with the agent's figure.
    /// A call between turns (a Codex sub-agent's) belongs to no turn: it is settled at once.
    pub(crate) fn call(&mut self, cost: f64, in_turn: bool) {
        if in_turn {
            self.estimate += cost;
        } else {
            self.confirmed += cost;
        }
    }

    /// Ends the open turn and returns its cost. `process_total` is the agent's own total for this process, if it
    /// reports one.
    pub(crate) fn end_turn(&mut self, process_total: Option<f64>) -> f64 {
        let turn = match process_total {
            Some(total) => (total - self.confirmed).max(0.0),
            None => self.estimate,
        };
        self.confirmed += turn;
        self.estimate = 0.0;
        turn
    }

    /// The session's cost so far, with the open turn's estimate.
    pub(crate) fn total(&self) -> f64 {
        self.base + self.confirmed + self.estimate
    }

    /// The session's settled cost: the total without the open turn's estimate.
    pub(crate) fn settled(&self) -> f64 {
        self.base + self.confirmed
    }
}

#[cfg(test)]
#[path = "cost_ledger_tests.rs"]
mod tests;
