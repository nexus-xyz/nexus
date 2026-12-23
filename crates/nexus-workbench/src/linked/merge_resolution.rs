//! SQLite cannot include a Git ref update in its transaction.
//! Record intent before moving a ref, then commit the notice and all sibling changes together.
//! Replay under the parent's keep gate. Recovery never writes to Git.
use std::path::PathBuf;

use super::{
    CompareKept, CompareUndone, NoticeKind, Result, SiblingError, Workbench, merged_notice, resolve_branch_tip,
};
use crate::{Emit, git};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Pending {
    pub kept: CompareKept,
    pub undo: bool,
    pub child_head: String,
}

impl Pending {
    pub fn save(&self, path: Option<&std::path::Path>) -> Result<()> {
        if let Some(path) = path {
            let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
            crate::private_fs::write(path, &bytes).map_err(|e| format!("Cannot record keep intent: {e}"))?;
        }
        Ok(())
    }

    fn notice(&self, title: &str, changed: Vec<String>) -> crate::event::WbEvent {
        let kept = &self.kept;
        if self.undo {
            NoticeKind::CompareUndone(CompareUndone {
                child: kept.child.clone(),
                group: kept.group.clone(),
                before_head: kept.before_head.clone(),
                merge_commit: kept.merge_commit.clone(),
            })
            .notice(format!("Undid keep of subsession \"{title}\" ({}).", kept.branch))
        } else {
            let text = if kept.merge_commit.is_some() {
                merged_notice(title, &kept.branch, &kept.into)
            } else {
                format!(
                    "{} already has everything \"{title}\" ({}) did.",
                    kept.into, kept.branch
                )
            };
            NoticeKind::CompareKept(CompareKept {
                discarded: changed,
                ..kept.clone()
            })
            .notice(text)
        }
    }
}

pub(super) fn clear(path: Option<&std::path::Path>) -> Result<()> {
    if let Some(path) = path
        && let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(format!("Could not clear the completed keep: {e}"));
    }
    Ok(())
}

impl Workbench {
    pub(super) fn journal(&self, parent: &str) -> Option<PathBuf> {
        self.store().keep_journal(parent)
    }

    pub(super) fn finish_resolution(
        &self,
        parent: &str,
        title: &str,
        pending: &Pending,
    ) -> Result<(Vec<String>, Vec<SiblingError>)> {
        let archive = !pending.undo;
        let (changed, mut errors) = self.append_atomic(|store| {
            let mut changed = Vec::new();
            let mut errors = Vec::new();
            for id in &pending.kept.discarded {
                let Some(mut record) = store.thread(id)?.filter(|r| {
                    self.in_scope(&r.scope)
                        && r.summary.parent_thread_id.as_deref() == Some(parent)
                        && r.summary.group_id == pending.kept.group
                }) else {
                    errors.push(SiblingError {
                        thread_id: id.clone(),
                        error: "Session no longer belongs to this comparison.".into(),
                    });
                    continue;
                };
                if record.summary.archived == archive || (archive && record.summary.dormant()) {
                    continue;
                }
                record.summary.archived = archive;
                record.summary.updated_at = crate::now_ms();
                if archive {
                    record.summary.limited = None;
                }
                store.save_thread(&record)?;
                changed.push(record.summary);
            }
            let notice = pending.notice(title, changed.iter().map(|s| s.id.clone()).collect());
            let stored = store.append(parent, crate::now_ms(), &notice)?;
            Ok(((changed, errors), vec![stored]))
        })?;
        for summary in &changed {
            if archive {
                if let Err(error) = self.stop_tree(&summary.id, None) {
                    errors.push(SiblingError {
                        thread_id: summary.id.clone(),
                        error,
                    });
                }
                self.on_archived(summary, None);
                self.put_to_rest(summary);
            }
            let fresh = self.record(&summary.id)?.summary;
            self.inner.host.emit(Emit::Thread(Box::new(fresh)));
        }
        clear(self.journal(parent).as_deref())?;
        Ok((changed.into_iter().map(|s| s.id).collect(), errors))
    }

    /// Caller holds the keep gate. A moved ref without an identifiable merge requires manual inspection.
    pub(crate) async fn recover_keep(&self, parent: &str) -> Result<()> {
        let Some(path) = self.journal(parent) else {
            return Ok(());
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let mut pending: Pending = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let kept = &pending.kept;
        let child = self.scoped_record(&kept.child)?;
        if child.summary.parent_thread_id.as_deref() != Some(parent) {
            return Err("The pending keep belongs to a different parent.".into());
        }
        let active = self.parent_active_keeps(parent)?.iter().any(|item| {
            item.child == kept.child && item.before_head == kept.before_head && item.merge_commit == kept.merge_commit
        });
        if active != pending.undo {
            return clear(Some(&path));
        }
        let target = self.resolve_target(&child, &self.scoped_record(parent)?)?;
        let completed = nexus_task::spawn_blocking(move || {
            let kept = &mut pending.kept;
            let head = resolve_branch_tip(&target.dir, &kept.into)?;
            if pending.undo {
                if Some(&head) == kept.merge_commit.as_ref() {
                    return Ok(None);
                }
                if head == kept.before_head {
                    return Ok(Some(pending));
                }
            } else {
                if head == kept.before_head {
                    return Ok(None);
                }
                if kept.merge_commit.as_ref().is_some_and(|id| *id == head)
                    || (kept.merge_commit.is_none()
                        && git::git(&target.dir, &["rev-parse", &format!("{head}^1")])? == kept.before_head
                        && git::git(&target.dir, &["rev-parse", &format!("{head}^2")])? == pending.child_head)
                {
                    kept.merge_commit = Some(head);
                    return Ok(Some(pending));
                }
            }
            Err::<_, String>(
                "The parent moved during an unfinished keep. Inspect its Git history before trying again.".into(),
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        if let Some(pending) = completed {
            self.finish_resolution(parent, &child.summary.title, &pending)?;
        } else {
            clear(Some(&path))?;
        }
        Ok(())
    }
}
