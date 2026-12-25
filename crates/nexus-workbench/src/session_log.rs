//! One session's log, as the core protocol's reads need it. A normal session's is the store's ([`Kept`]). A session on
//! an agent of the person's own has another ([`crate::store::custom_log`]). An app reads both in one way.

use crate::Result;
use crate::event::StoredEvent;
use crate::store::Reader;

pub(crate) trait Log {
    /// The seq of the last event. 0: there is none.
    fn head(&self) -> Result<i64>;
    /// At most `limit` events after event `after`, oldest first.
    fn from(&self, after: i64, limit: usize) -> Result<Vec<StoredEvent>>;
    /// The events of `kinds` (their names on the wire) with `after < seq < before`, oldest first.
    fn of_kinds(&self, kinds: &[&str], after: i64, before: i64) -> Result<Vec<StoredEvent>>;
    /// The last event up to `seq` that started or ended a turn.
    fn turn_mark(&self, seq: i64) -> Result<Option<StoredEvent>>;
}

/// The log of session `1` in the store.
pub(crate) struct Kept<'a>(pub(crate) &'a Reader, pub(crate) &'a str);

impl Log for Kept<'_> {
    fn head(&self) -> Result<i64> {
        self.0.latest_event_seq(self.1)
    }

    fn from(&self, after: i64, limit: usize) -> Result<Vec<StoredEvent>> {
        self.0.events_from(self.1, after, limit)
    }

    fn of_kinds(&self, kinds: &[&str], after: i64, before: i64) -> Result<Vec<StoredEvent>> {
        self.0.events_of_kinds(self.1, kinds, after, before)
    }

    fn turn_mark(&self, seq: i64) -> Result<Option<StoredEvent>> {
        self.0.turn_mark(self.1, seq)
    }
}
