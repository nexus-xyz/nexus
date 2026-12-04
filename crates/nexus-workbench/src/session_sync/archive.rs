//! One archive on every device. A synced session archived on this computer is archived in Gateway, so the web app and
//! the person's other devices leave it out. One archived elsewhere (the web app, Nexus, another computer) is archived
//! here. The last archive both sides agreed on says which side changed since.

use std::time::Duration;

use crate::{ThreadPatch, Workbench};

/// How often this computer compares archives with Gateway.
pub(super) const ARCHIVE_INTERVAL: Duration = Duration::from_secs(60);

/// One synced session, as [`crate::store::Store::sync_archives`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub local: String,
    pub sync_id: String,
    pub here: bool,
    pub agreed: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Both sides hold the archive they last agreed on.
    Nothing,
    /// Both sides hold `value`: record it as agreed.
    Agree(bool),
    /// Gateway changed: set `value` here.
    Pull(bool),
    /// This computer changed: set `value` in Gateway.
    Push(bool),
}

/// What to do for one session: `here` and `there` are its archive on this computer and in Gateway, `agreed` the last
/// archive both held. With one flag, when the two sides differ, exactly one of them still holds the agreed value: the
/// other one changed. Before a first agreement an archive on either side wins, so a session archived before this
/// computer compared archives stays archived.
pub(super) fn step(here: bool, there: bool, agreed: Option<bool>) -> Step {
    match agreed {
        _ if here == there && agreed == Some(here) => Step::Nothing,
        _ if here == there => Step::Agree(here),
        None => {
            if there {
                Step::Pull(true)
            } else {
                Step::Push(true)
            }
        }
        Some(agreed) if here != agreed => Step::Push(here),
        Some(_) => Step::Pull(there),
    }
}

impl Workbench {
    /// One comparison of every synced session's archive with Gateway's. Returns how many sessions changed on either
    /// side. A Gateway that keeps no archive, or one that cannot be reached, changes nothing.
    pub async fn sync_archives_once(&self) -> usize {
        if !self.persistent() {
            return 0;
        }
        let Some(backend) = self.inner.host.session_sync() else {
            return 0;
        };
        if !backend.allow_local_cache() || !self.sync_current(backend.as_ref()) {
            return 0;
        }
        let Ok(Some(there)) = backend.archives().await else {
            return 0;
        };
        let Ok(rows) = self.store().sync_archives(backend.identity()) else {
            return 0;
        };
        let mut changed = 0;
        for row in rows {
            // A session Gateway does not list (deleted there, or past the pages read) is left alone.
            let Some(&there) = there.get(&row.sync_id) else {
                continue;
            };
            let (value, done) = match step(row.here, there, row.agreed) {
                Step::Nothing => continue,
                Step::Agree(value) => (value, false),
                Step::Push(value) => match backend.set_archived(&row.sync_id, value).await {
                    Ok(()) => (value, true),
                    Err(_) => continue,
                },
                // A running session is archived once it stops: the next comparison does it.
                Step::Pull(_) if self.is_live(&row.local) => continue,
                Step::Pull(value) => {
                    let patch = ThreadPatch {
                        archived: Some(value),
                        ..Default::default()
                    };
                    match self.update(&row.local, patch) {
                        Ok(_) => (value, true),
                        Err(_) => continue,
                    }
                }
            };
            // Unrecorded, the next comparison sees the same two sides agree and records it then.
            let _ = self.store().sync_archive_agreed(&row.local, value);
            changed += usize::from(done);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::{Step, step};

    #[test]
    fn the_side_that_left_the_agreed_archive_wins() {
        // Agreed and unchanged.
        assert_eq!(step(false, false, Some(false)), Step::Nothing);
        assert_eq!(step(true, true, Some(true)), Step::Nothing);
        // Both sides reached the same archive.
        assert_eq!(step(true, true, Some(false)), Step::Agree(true));
        assert_eq!(step(false, false, None), Step::Agree(false));
        assert_eq!(step(true, true, None), Step::Agree(true));
        assert_eq!(step(false, false, Some(true)), Step::Agree(false));
        // Archived or brought back here.
        assert_eq!(step(true, false, Some(false)), Step::Push(true));
        assert_eq!(step(false, true, Some(true)), Step::Push(false));
        // Archived or brought back elsewhere.
        assert_eq!(step(false, true, Some(false)), Step::Pull(true));
        assert_eq!(step(true, false, Some(true)), Step::Pull(false));
        // Before a first agreement, an archive on either side wins.
        assert_eq!(step(true, false, None), Step::Push(true));
        assert_eq!(step(false, true, None), Step::Pull(true));
    }
}
