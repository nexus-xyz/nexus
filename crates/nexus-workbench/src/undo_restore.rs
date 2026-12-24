//! Takes back a "Restore to here", until the next message. The files are again as they were before it, from the copy
//! that it kept (`made_files.rs`), and the turns after it are in the conversation again: the agent has not started
//! since, so it did not forget them yet.

use std::collections::HashSet;

use nexus_session_types::event::NoticeKind;

use crate::changes_source::checkpoint_prefix;
use crate::made_files::PlanBack;
use crate::{Result, Reverting, StoredEvent, WbEvent, WentBack, Workbench, git};

/// The restores that were taken back, by their own events.
pub(crate) fn taken_back(events: &[StoredEvent]) -> HashSet<i64> {
    let undone = |stored: &StoredEvent| match stored.event {
        WbEvent::RevertUndone { revert, .. } => Some(revert),
        _ => None,
    };
    events.iter().filter_map(undone).collect()
}

/// Whether the agent's next start must take it to an exact point: a rewound message is what it does last.
pub(crate) fn rewind_required(events: &[StoredEvent]) -> bool {
    let taken_back = taken_back(events);
    let last = events.iter().rev().find_map(|stored| match &stored.event {
        WbEvent::Rewind { .. } => Some(true),
        WbEvent::Revert { .. } if taken_back.contains(&stored.seq) => None,
        WbEvent::Revert { .. } => Some(false),
        event if event.notice_kind() == Some(NoticeKind::AgentContextReset) => Some(false),
        _ => None,
    });
    last.unwrap_or(false)
}

/// A restore, as its event says it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Restore {
    seq: i64,
    turn: i64,
    files: u32,
    copy: Option<String>,
}

/// The restore that can be taken back: the last one, when nothing came after it that builds on it.
fn last_restore(events: &[StoredEvent]) -> Option<Restore> {
    let undone = taken_back(events);
    for stored in events.iter().rev() {
        match &stored.event {
            WbEvent::Revert { .. } if undone.contains(&stored.seq) => {}
            WbEvent::Revert { turn, files, copy } => {
                return Some(Restore {
                    seq: stored.seq,
                    turn: *turn,
                    files: *files,
                    copy: copy.clone(),
                });
            }
            WbEvent::User { .. }
            | WbEvent::TurnStart { .. }
            | WbEvent::TurnEnd { .. }
            | WbEvent::Rewind { .. }
            | WbEvent::AgentSwitched { .. } => return None,
            event @ WbEvent::Notice { .. }
                if matches!(
                    event.notice_kind(),
                    Some(NoticeKind::Moved | NoticeKind::AgentContextReset)
                ) =>
            {
                return None;
            }
            _ => {}
        }
    }
    None
}

impl Workbench {
    /// What [`Workbench::undo_restore`] would do to the files, for the person to confirm.
    pub async fn undo_restore_preview(&self, thread_id: &str) -> Result<WentBack> {
        self.checkpoint_written(thread_id).await;
        match self.plan_undo(thread_id)?.1 {
            Some(plan) => plan.take(false).await,
            None => Ok(WentBack::default()),
        }
    }

    /// Takes back the session's last restore: its files, and its place in the conversation. Refused once a message was
    /// sent, for the agent then went on from there. What the person changed since the restore is first in a copy too,
    /// and a file that nothing shows as the restore's stays: the answer names it.
    pub async fn undo_restore(&self, thread_id: &str) -> Result<WentBack> {
        self.checkpoint_written(thread_id).await;
        // No message starts the agent while its files are written.
        let _reverting = Reverting::hold(self, thread_id)?;
        if self.live(thread_id).is_some() || self.record(thread_id)?.summary.status.busy() {
            return Err("The agent is working again, so the restore can't be undone.".into());
        }
        let (restore, plan) = self.plan_undo(thread_id)?;
        let back = match plan {
            Some(plan) => plan.take(true).await?,
            None => WentBack::default(),
        };
        let files = back.files;
        let logged = self.append(
            thread_id,
            WbEvent::RevertUndone {
                revert: restore.seq,
                files,
            },
        )?;
        // The agent has the results again that it read in those turns.
        if let Err(error) = self.raise_cursors(thread_id) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        // As after a restore: the next turn's changes are counted from here.
        self.checkpoint_after_restore(thread_id, logged.seq).await;
        Ok(back)
    }

    /// The restore to take back, and its files. No plan: it changed none.
    fn plan_undo(&self, thread_id: &str) -> Result<(Restore, Option<PlanBack>)> {
        let record = self.record(thread_id)?;
        let events = self.reader().events_after(thread_id, 0)?;
        let restore = last_restore(&events)
            .ok_or("There is no restore to undo: the session went on after it, or there was none.")?;
        let copy = match &restore.copy {
            Some(copy) => copy.clone(),
            None if restore.files == 0 => return Ok((restore, None)),
            None => return Err("That restore kept no copy of the files, so it can't be undone.".into()),
        };
        if record
            .summary
            .worktree
            .as_ref()
            .is_some_and(|worktree| worktree.removed)
        {
            return Err("This session's worktree was removed, so its files can't come back.".into());
        }
        let dir = self
            .workdir(&record)
            .ok_or_else(|| "This session's folder is gone.".to_string())?;
        if !git::refs(&dir, &copy).is_ok_and(|names| names.contains(&copy)) {
            return Err("The copy of the files from before that restore is gone, so it can't be undone.".into());
        }
        let put = format!("{}{:010}", checkpoint_prefix(thread_id), restore.turn);
        let plan = PlanBack::undo(thread_id, dir, copy, put, &events);
        Ok((restore, Some(plan)))
    }

    /// The folder as a restore, or its undo, left it: the next turn's changes are counted from here, not from the turn
    /// before it. Named apart from turn ends (a letter after the number), so it is never listed as a turn of its own.
    pub(crate) async fn checkpoint_after_restore(&self, thread_id: &str, seq: i64) {
        let Some(dir) = self.record(thread_id).ok().and_then(|record| self.workdir(&record)) else {
            return;
        };
        let refname = format!("{}{seq:010}r", checkpoint_prefix(thread_id));
        let written = nexus_task::spawn_blocking(move || git::checkpoint(&dir, &refname)).await;
        if let Err(error) = written.map_err(|error| error.to_string()).and_then(|written| written) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }
}

#[cfg(test)]
#[path = "undo_restore_tests.rs"]
mod tests;
