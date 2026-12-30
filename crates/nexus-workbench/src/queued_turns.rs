//! The person's messages the agent has not been given yet, kept across a host restart.
//!
//! A message waits for its agent in `LiveState::turns`, which a host restart loses. So each of the person's messages
//! is also owed in the `queued_turns` table (store/queued_turns.rs), written in the transaction that logs its `User`
//! row ([`Workbench::log_person`]). It stays owed until one event settles it:
//!
//! - `QueueDelivered`: the agent was given a message that waited behind another turn. A message that starts a turn at
//!   once needs no event: its `TurnStart` follows it.
//! - `QueueDropped`: its send was refused, and the sender has the error.
//! - `QueueCancel`: the person took it back.
//!
//! The store settles the row when it logs any of the three (`Store::append`), so the log and the table agree. Nothing
//! else drops a message: when its agent, Nexus or the computer stops, it is kept ([`crate::kept_line`]).

use crate::event::{StoredEvent, WbEvent};
use crate::{Result, Workbench, now_ms};

impl Workbench {
    /// Logs `user`, the person's message to session `thread_id`, and owes it to the agent in the same transaction.
    /// With `message_id`, keeps that id too ([`crate::send_once`]): None, logging nothing, when a send with that id
    /// was logged first.
    pub(crate) fn log_person(
        &self,
        thread_id: &str,
        message_id: Option<&str>,
        user: WbEvent,
    ) -> Result<Option<StoredEvent>> {
        self.append_atomic(|store| {
            if let Some(id) = message_id {
                crate::bot_turns::refuse_cancelled(store, thread_id, id)?;
            }
            if let Some(id) = message_id
                && store.sent_seq(thread_id, id)?.is_some()
            {
                return Ok((None, Vec::new()));
            }
            let row = crate::bot_turns::log_user(store, thread_id, message_id, &user)?;
            if let Some(id) = message_id {
                store.keep_sent(thread_id, id, row.seq, row.at)?;
            }
            store.owe_turn(thread_id, row.seq, row.at)?;
            Ok((Some(row.clone()), vec![row]))
        })
    }

    /// The agent was just given message `seq`. A message that `waited` behind another turn logs `QueueDelivered`.
    pub(crate) fn give_owed(&self, thread_id: &str, seq: i64, waited: bool) -> Result<()> {
        self.append_atomic(|store| {
            if !store.settle_turn(thread_id, seq)? || !waited {
                return Ok(((), Vec::new()));
            }
            let row = store.append(thread_id, now_ms(), &WbEvent::QueueDelivered { seq })?;
            Ok(((), vec![row]))
        })
    }

    /// Logs `QueueDropped` for each of `seqs` still owed: the agent will not be given it. How many it dropped. A
    /// Gateway-owned session's dropped inputs get their last end too ([`crate::bot_turns`]).
    pub(crate) fn drop_owed(&self, thread_id: &str, seqs: &[i64]) -> Result<usize> {
        self.append_atomic(|store| {
            let mut rows = Vec::new();
            let mut dropped = Vec::new();
            for &seq in seqs {
                if store.settle_turn(thread_id, seq)? {
                    rows.push(store.append(thread_id, now_ms(), &WbEvent::QueueDropped { seq })?);
                    dropped.push(seq);
                }
            }
            let count = rows.len();
            rows.extend(crate::bot_turns::settle_dropped(store, thread_id, &dropped, now_ms())?);
            Ok((count, rows))
        })
    }

    /// Message `seq` was refused after it was logged, and its sender has the error. If it is still owed, this logs its
    /// `QueueDropped` and forgets its id, so the same message sent again reaches the agent. One that is owed no more was
    /// given to the agent or taken back: its id stays. So does the id of an input to a session Gateway owns: its receipt
    /// says that it was cancelled ([`crate::bot_turns`]).
    pub(crate) fn refuse_owed(&self, thread_id: &str, seq: i64) -> Result<()> {
        self.append_atomic(|store| {
            if !store.settle_turn(thread_id, seq)? {
                return Ok(((), Vec::new()));
            }
            let mut rows = vec![store.append(thread_id, now_ms(), &WbEvent::QueueDropped { seq })?];
            if crate::bot_turns::owned(store, thread_id)? {
                rows.extend(crate::bot_turns::settle_dropped(store, thread_id, &[seq], now_ms())?);
            } else {
                store.forget_sent(thread_id, seq)?;
            }
            Ok(((), rows))
        })
    }
}
