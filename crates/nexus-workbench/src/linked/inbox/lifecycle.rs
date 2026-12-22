//! How an inbox message ends without a delivery: its sender rewrites or cancels it, or it expires (its time ran out,
//! or its recipient was archived). The sender learns of expiry by notice or in its archive tool result.

use super::frame::{self, Expiry};
use crate::Workbench;
use crate::event::{InboxRelation, InboxStatus, WbEvent};
use crate::now_ms;
use crate::store::InboxRow;

impl Workbench {
    /// Rewrites waiting message `row`. False when it no longer waits.
    pub(crate) fn inbox_rewrite(
        &self,
        row: &InboxRow,
        text: &str,
        setup_authority: Option<&super::Authority>,
    ) -> crate::Result<bool> {
        self.append_atomic_with(
            |store| {
                if !store.inbox_set_body(row.id, text)? {
                    return Ok((false, Vec::new()));
                }
                let edited = store.append(
                    &row.thread_id,
                    now_ms(),
                    &WbEvent::InboxEdited {
                        inbox_id: row.id,
                        text: text.into(),
                    },
                )?;
                Ok((true, vec![edited]))
            },
            |changed| {
                if *changed {
                    self.setup_provenance()
                        .restrict(&super::Evidence::Inbox(row.id), setup_authority);
                }
            },
        )
    }

    /// Takes back waiting message `row` for its sender, and gives back its automatic turn. False when it no longer
    /// waits.
    pub(crate) fn inbox_cancel(&self, row: &InboxRow) -> crate::Result<bool> {
        let cancelled = self.inbox_end(row, InboxStatus::Cancelled, "sender")?;
        if cancelled {
            self.inbox_refund(row);
        }
        Ok(cancelled)
    }

    /// Takes back waiting message `row` whose send was refused: its sender was told, and its turn was already given
    /// back.
    pub(crate) fn inbox_withdraw(&self, row: &InboxRow) {
        let withdrawn = self
            .inbox_end(row, InboxStatus::Cancelled, "refused")
            .and_then(|_| self.store().inbox_uncount(row.id));
        if let Err(error) = withdrawn {
            eprintln!("nexus-workbench: {}: {error}", row.thread_id);
        }
    }

    /// Every message whose time ran out expires, and bounces. Rows that ended longer than the time to live ago go.
    pub(crate) fn expire_inbox(&self) {
        let now = now_ms();
        match self.reader().inbox_expired(now) {
            Ok(rows) => {
                for row in &rows {
                    self.inbox_expire(row, Expiry::Ttl, None);
                }
            }
            Err(error) => eprintln!("nexus-workbench: inbox: {error}"),
        }
        if let Err(error) = self.store().inbox_prune(now - super::TTL_MS) {
            eprintln!("nexus-workbench: inbox: {error}");
        }
    }

    /// Expires messages waiting for an archived or deleted session. Returns IDs to report to `archiver`.
    pub(crate) fn expire_inbox_of(&self, thread_id: &str, expiry: Expiry, archiver: Option<&str>) -> Vec<i64> {
        let rows = match self.store().inbox_pending(thread_id, usize::MAX) {
            Ok(rows) => rows,
            Err(error) => {
                eprintln!("nexus-workbench: {thread_id}: {error}");
                return Vec::new();
            }
        };
        let mut ids: Vec<_> = rows
            .iter()
            .filter_map(|row| self.inbox_expire(row, expiry, archiver))
            .collect();
        ids.sort_unstable();
        ids
    }

    /// Expires the row and refunds its turn. Returns its ID for the archiver's result or sends an expiry notice.
    /// A notice or a message whose sender is gone expires without a report.
    fn inbox_expire(&self, row: &InboxRow, expiry: Expiry, archiver: Option<&str>) -> Option<i64> {
        let expired = match self.inbox_end(row, InboxStatus::Expired, expiry.reason()) {
            Ok(expired) => expired,
            Err(error) => {
                eprintln!("nexus-workbench: {}: {error}", row.thread_id);
                return None;
            }
        };
        if !expired {
            return None;
        }
        self.inbox_refund(row);
        if row.relation == InboxRelation::Notice || !matches!(self.reader().thread(&row.sender_id), Ok(Some(_))) {
            return None;
        }
        if archiver == Some(row.sender_id.as_str()) {
            return Some(row.id);
        }
        let record = self.reader().thread(&row.thread_id).ok().flatten();
        let title = record.as_ref().map(|r| r.summary.title.clone()).unwrap_or_default();
        let mut bounce = frame::bounce(row.id, &title, expiry);
        // A handed-off session's successor is named, so the sender can send it there.
        if expiry == Expiry::Archived
            && let Some(next) = record.and_then(|r| self.reader().successor(&row.thread_id, &r.scope).ok().flatten())
        {
            bounce = format!("{bounce} {}", frame::handed_off(&next));
        }
        match self.inbox_accept(
            &row.thread_id,
            &title,
            &row.sender_id,
            InboxRelation::Notice,
            &bounce,
            super::Taken::NOTICE,
        ) {
            Ok(_) => self.poke_inbox(&row.sender_id),
            Err(error) => eprintln!("nexus-workbench: {}: {}", row.sender_id, error.message),
        }
        None
    }

    /// Moves waiting message `row` to `state` for `reason`, logged in its recipient's log. False when it no longer
    /// waits.
    fn inbox_end(&self, row: &InboxRow, state: InboxStatus, reason: &str) -> crate::Result<bool> {
        self.append_atomic_with(
            |store| {
                if !store.inbox_set_state(row.id, InboxStatus::Pending, state, Some(reason), None)? {
                    return Ok((false, Vec::new()));
                }
                let logged = store.append(
                    &row.thread_id,
                    now_ms(),
                    &WbEvent::InboxState {
                        inbox_id: row.id,
                        state,
                        reason: Some(reason.into()),
                        delivered_seq: None,
                    },
                )?;
                Ok((true, vec![logged]))
            },
            |changed| {
                if *changed {
                    self.setup_provenance().remove(&super::Evidence::Inbox(row.id));
                }
            },
        )
    }
}
