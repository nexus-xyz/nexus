//! Why a window's project links write didn't land, and whether that can clear by itself (#2061, D269). The window
//! tries again later after a refusal that passes, and holds the links after one that lasts.
//!
//! - Passes: the background service wasn't reached yet, or the connection dropped or timed out before its answer; the
//!   store was busy with another writer.
//! - Lasts: the window's authority ended; the service needs an update or was closed; the store refused the links.

use crate::CallError;
use crate::machine::Status;

/// The text of a write whose authority ended before it ran.
pub(crate) const EXPIRED: &str = "This command's original source authority expired.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkRefusal {
    /// May clear by itself: sending the same links again later can work.
    Passing(String),
    /// Stays until something changes: the same links would be refused again.
    Lasting(String),
}

impl LinkRefusal {
    /// Whether the same write may work later.
    pub fn passes(&self) -> bool {
        matches!(self, LinkRefusal::Passing(_))
    }

    pub fn message(&self) -> &str {
        match self {
            LinkRefusal::Passing(message) | LinkRefusal::Lasting(message) => message,
        }
    }

    /// The store's own error, on this app's workbench or the service's.
    pub(crate) fn of_store(error: String) -> Self {
        if busy(&error) {
            LinkRefusal::Passing(error)
        } else {
            LinkRefusal::Lasting(error)
        }
    }

    /// The service's answer to a relayed write, with the connection's `status` when it failed. A write whose
    /// authority ended is classed by the caller before this.
    pub(crate) fn of_relay(error: CallError, status: &Status) -> Self {
        let message = |error: &CallError| error.message().replace("this machine", "the background service");
        match error {
            CallError::NotSent(_) if matches!(status, Status::NeedsUpdate { .. } | Status::Closed) => {
                LinkRefusal::Lasting(message(&error))
            }
            CallError::NotSent(_) | CallError::MaybeApplied(_) => LinkRefusal::Passing(message(&error)),
            CallError::Refused(answer) => Self::of_store(answer),
        }
    }
}

impl From<LinkRefusal> for String {
    fn from(refusal: LinkRefusal) -> String {
        match refusal {
            LinkRefusal::Passing(message) | LinkRefusal::Lasting(message) => message,
        }
    }
}

/// SQLite's busy and locked errors, as rusqlite words them: another connection holds the store past its busy wait.
fn busy(error: &str) -> bool {
    error.contains("database is locked") || error.contains("database table is locked")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_connection_a_lost_answer_or_a_busy_store_passes() {
        let unreachable = Status::Unreachable {
            error: "refused".into(),
            retry_in_secs: 1,
        };
        let cases = [
            (
                CallError::NotSent("Not connected to this machine yet.".into()),
                &unreachable,
                true,
            ),
            (CallError::NotSent("x".into()), &Status::Updating, true),
            (CallError::NotSent("x".into()), &Status::Closed, false),
            (
                CallError::MaybeApplied("Lost the connection to the machine.".into()),
                &Status::Closed,
                true,
            ),
            (
                CallError::Refused("workbench store: database is locked".into()),
                &unreachable,
                true,
            ),
            (
                CallError::Refused("workbench store: no such table".into()),
                &unreachable,
                false,
            ),
        ];
        for (error, status, passes) in cases {
            let said = format!("{error:?} at {status:?}");
            assert_eq!(LinkRefusal::of_relay(error, status).passes(), passes, "{said}");
        }
        assert!(LinkRefusal::of_store("workbench store: database table is locked".into()).passes());
        assert!(!LinkRefusal::of_store("workbench store: constraint failed".into()).passes());
    }

    /// The words come from rusqlite: a change there would make a busy store look lasting.
    #[test]
    fn a_busy_store_reads_as_busy() {
        for code in [rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_LOCKED] {
            let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
            assert!(busy(&format!("workbench store: {error}")), "{error}");
        }
    }
}
