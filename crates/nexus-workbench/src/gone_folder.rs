//! What a session answers when the folder it works in is gone.
use crate::session_feed::Moved;
use crate::store::ThreadRecord;
use crate::{Result, Workbench};

/// Refuses what needs the session's folder when it is gone. `so`: what the session cannot do.
///
/// Nothing tells Nexus that another app removed the folder. So a refusal has every list read the session again, and its
/// row says `removed` right after.
pub(crate) fn refuse_gone(workbench: &Workbench, record: &ThreadRecord, so: &str) -> Result<()> {
    let worktree = workbench.worktree_of(record);
    let Some(refusal) = worktree.and_then(|worktree| worktree.gone(so)) else {
        return Ok(());
    };
    let id = record.summary.id.clone();
    workbench.inner.host.moved(Moved::Session(id));
    Err(refusal)
}

/// The same for a message, before anything is logged.
pub(crate) fn refuse_message(workbench: &Workbench, record: &ThreadRecord) -> Result<()> {
    refuse_gone(workbench, record, "it can't run any more")
}
