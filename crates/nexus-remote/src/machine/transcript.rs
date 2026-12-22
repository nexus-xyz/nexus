//! Durable transcript progress and the position reached by live pushes.

use std::{collections::HashMap, ops::RangeInclusive};

#[derive(Default)]
pub(super) struct Transcript(HashMap<String, Cursor>);

#[derive(Default)]
struct Cursor {
    /// Start of the initial history window. Rows before it can be read separately.
    history_start: i64,
    /// Last consecutive row reached from the initial history window.
    durable_through: i64,
    /// The last original row processed on this connection.
    wire_through: i64,
    /// Applied ranges outside the durable prefix that a push can still encounter.
    applied: Vec<RangeInclusive<i64>>,
    /// Reading a lost row back failed on this connection: the next connection's catch-up reads it.
    heal_failed: bool,
}

impl Cursor {
    /// The host held no other row up to `last`: every row up to it is in the durable prefix now.
    fn complete_through(&mut self, last: i64) {
        if last > self.durable_through {
            let rows = self.merge_applied(self.durable_through.saturating_add(1), last);
            self.durable_through = *rows.end();
        }
    }

    fn apply(&mut self, first: i64, last: i64) {
        if self.durable_through == 0 {
            self.history_start = first;
            self.durable_through = first.saturating_sub(1);
        }
        let older_first = first.max(self.wire_through.saturating_add(1));
        let older_last = last.min(self.history_start.saturating_sub(1));
        if older_first <= older_last {
            let older = self.merge_applied(older_first, older_last);
            self.applied.push(older);
        }

        let next = self.durable_through.saturating_add(1);
        let first = first.max(next);
        if first > last {
            return;
        }
        let rows = self.merge_applied(first, last);
        if *rows.start() == next {
            self.durable_through = *rows.end();
        } else {
            self.applied.push(rows);
        }
    }

    fn merge_applied(&mut self, mut first: i64, mut last: i64) -> RangeInclusive<i64> {
        self.applied.retain(|rows| {
            if *rows.end() < first.saturating_sub(1) || *rows.start() > last.saturating_add(1) {
                return true;
            }
            first = first.min(*rows.start());
            last = last.max(*rows.end());
            false
        });
        first..=last
    }

    fn has_applied(&self, seq: i64) -> bool {
        (self.history_start <= seq && seq <= self.durable_through)
            || self.applied.iter().any(|rows| rows.contains(&seq))
    }
}

pub(super) enum Source {
    CatchUp,
    Wire,
}

pub(super) enum Delivery {
    Push,
    Retire,
    Skip,
}

impl Transcript {
    pub(super) fn holds(&self, thread: &str) -> bool {
        self.0.contains_key(thread)
    }

    pub(super) fn cursors(&self) -> Vec<(String, i64)> {
        self.0
            .iter()
            .map(|(thread, cursor)| (thread.clone(), cursor.durable_through))
            .collect()
    }

    pub(super) fn forget(&mut self, thread: &str) {
        self.0.remove(thread);
    }

    pub(super) fn begin_connection(&mut self) {
        for cursor in self.0.values_mut() {
            // The old queue is gone. Sparse applied rows still sit beyond the next catch-up cursor.
            cursor.wire_through = cursor.durable_through;
            cursor.applied.retain(|rows| *rows.end() > cursor.durable_through);
            cursor.heal_failed = false;
        }
    }

    /// Where to read `thread` again from, when a live row passed a row that never arrived. The host pushes a session's
    /// rows in order on one connection, so that row was lost on the way, and no later push brings it.
    pub(super) fn hole(&self, thread: &str) -> Option<i64> {
        let cursor = self.0.get(thread)?;
        (cursor.wire_through > cursor.durable_through && !cursor.heal_failed).then_some(cursor.durable_through)
    }

    /// The read from [`Transcript::hole`] ended. `read`: the last row the host held, when it answered; then no other
    /// row exists up to the live position, and the hole closes even if the host no longer holds its rows.
    pub(super) fn healed(&mut self, thread: &str, read: Result<Option<i64>, ()>) {
        let Some(cursor) = self.0.get_mut(thread) else {
            return;
        };
        match read {
            Ok(last) => {
                let through = last.unwrap_or(0).max(cursor.wire_through);
                cursor.complete_through(through);
            }
            Err(()) => cursor.heal_failed = true,
        }
    }

    pub(super) fn read_page(&mut self, thread: &str, rows: Option<(i64, i64)>) {
        let cursor = self.0.entry(thread.to_owned()).or_default();
        if let Some((first, last)) = rows {
            cursor.apply(first, last);
        }
    }

    pub(super) fn observe(&mut self, thread: &str, seq: i64, source: Source) -> Delivery {
        let cursor = self.0.entry(thread.to_owned()).or_default();
        // A read-back row ([`Transcript::hole`]) is below the live position: only whether it was applied decides.
        if matches!(source, Source::Wire) && seq <= cursor.wire_through {
            return Delivery::Skip;
        }
        let applied = cursor.has_applied(seq);
        match source {
            Source::CatchUp if applied => Delivery::Skip,
            Source::CatchUp => {
                cursor.apply(seq, seq);
                Delivery::Push
            }
            Source::Wire => {
                cursor.wire_through = seq;
                cursor
                    .applied
                    .retain(|rows| *rows.end() >= cursor.history_start || *rows.end() > seq);
                if applied {
                    return Delivery::Retire;
                }
                cursor.apply(seq, seq);
                Delivery::Push
            }
        }
    }
}
