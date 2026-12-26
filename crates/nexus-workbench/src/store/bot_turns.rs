//! What the host keeps for sessions that Gateway owns (crate::bot_turns): the owner of each such session, and a
//! receipt per input Gateway sent it (`wb_send`'s `messageId`).
//!
//! A receipt moves `queued` (its `User` row is logged) → `started` (a turn began for it) → `ended` (that turn's last
//! end), or to `cancelled` (it never started: taken back, dropped, or refused before it arrived). A turn that a host
//! stop cut keeps its receipt `started` with `cut` set until a resumed turn takes it over or it is settled. Each
//! change is written in the transaction that logs the event it stands for, so a receipt never says more than the log.

use rusqlite::{OptionalExtension, Row, params};

use super::{Store, sql};
use crate::Result;

pub(super) const SCHEMA: &str = "
create table if not exists thread_owner (
  thread_id text primary key,
  owner text not null,
  fenced_at integer
);
create table if not exists message_receipts (
  thread_id text not null,
  message_id text not null,
  state text not null,
  turn_seq integer,
  turn_id text,
  cut integer not null default 0,
  status text,
  reason text,
  at integer not null,
  updated_at integer not null,
  primary key (thread_id, message_id)
);
create index if not exists message_receipts_turn on message_receipts (thread_id, turn_seq);
create index if not exists message_receipts_at on message_receipts (at);
";

/// How long a receipt is kept: as long as a sent message's id ([`super::sent_messages`]).
const KEEP_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// Where an input Gateway sent stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiptState {
    Queued,
    Started,
    Ended,
    Cancelled,
}

impl ReceiptState {
    fn parse(text: &str) -> ReceiptState {
        match text {
            "queued" => ReceiptState::Queued,
            "started" => ReceiptState::Started,
            "ended" => ReceiptState::Ended,
            _ => ReceiptState::Cancelled,
        }
    }
}

/// One input's receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Receipt {
    pub message_id: String,
    pub state: ReceiptState,
    /// The event that begins the turn carrying it: its `User` row, or the notice of the turn that resumes it.
    pub turn_seq: Option<i64>,
    pub turn_id: Option<String>,
    /// A host stop cut its turn, which may resume.
    pub cut: bool,
    /// How its last turn ended (`completed`, `interrupted`, `error`), once ended.
    pub status: Option<String>,
    /// Why it was cancelled or settled without its own end: `dropped`, `not_resumed`, `cancelled`.
    pub reason: Option<String>,
}

const COLUMNS: &str = "message_id, state, turn_seq, turn_id, cut, status, reason";

fn receipt(row: &Row) -> rusqlite::Result<Receipt> {
    Ok(Receipt {
        message_id: row.get(0)?,
        state: ReceiptState::parse(&row.get::<_, String>(1)?),
        turn_seq: row.get(2)?,
        turn_id: row.get(3)?,
        cut: row.get::<_, i64>(4)? != 0,
        status: row.get(5)?,
        reason: row.get(6)?,
    })
}

impl Store {
    /// Who owns session `thread_id` when not the person: `gateway` for a bot's conversation.
    pub(crate) fn thread_owner(&self, thread_id: &str) -> Result<Option<String>> {
        self.db
            .prepare_cached("select owner from thread_owner where thread_id = ?1")
            .map_err(sql)?
            .query_row([thread_id], |row| row.get(0))
            .optional()
            .map_err(sql)
    }

    /// The sessions `owner` owns.
    pub(crate) fn owned_threads(&self, owner: &str) -> Result<Vec<String>> {
        self.db
            .prepare_cached("select thread_id from thread_owner where owner = ?1")
            .map_err(sql)?
            .query_map([owner], |row| row.get(0))
            .map_err(sql)?
            .collect::<std::result::Result<Vec<String>, _>>()
            .map_err(sql)
    }

    /// Records that `owner` owns session `thread_id`. An owner, once set, stays.
    pub(crate) fn set_thread_owner(&self, thread_id: &str, owner: &str) -> Result<()> {
        self.db
            .execute(
                "insert into thread_owner (thread_id, owner) values (?1, ?2) on conflict (thread_id) do nothing",
                params![thread_id, owner],
            )
            .map(drop)
            .map_err(sql)
    }

    /// The sessions `owner` owns that are fenced: they take no more input.
    pub(crate) fn fenced_threads(&self, owner: &str) -> Result<Vec<String>> {
        self.db
            .prepare_cached("select thread_id from thread_owner where owner = ?1 and fenced_at is not null")
            .map_err(sql)?
            .query_map([owner], |row| row.get(0))
            .map_err(sql)?
            .collect::<std::result::Result<Vec<String>, _>>()
            .map_err(sql)
    }

    /// Fences owned session `thread_id` at `at`, for good. A second fence keeps the first time.
    pub(crate) fn fence_thread(&self, thread_id: &str, at: i64) -> Result<()> {
        self.db
            .execute(
                "update thread_owner set fenced_at = coalesce(fenced_at, ?2) where thread_id = ?1",
                params![thread_id, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// The inputs of session `thread_id` still waiting for their turn, oldest first.
    pub(crate) fn queued_receipts(&self, thread_id: &str) -> Result<Vec<Receipt>> {
        self.db
            .prepare_cached(&format!(
                "select {COLUMNS} from message_receipts where thread_id = ?1 and state = 'queued' order by turn_seq"
            ))
            .map_err(sql)?
            .query_map([thread_id], receipt)
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<Receipt>>>()
            .map_err(sql)
    }

    /// Input `message_id`'s receipt in session `thread_id`.
    pub(crate) fn receipt(&self, thread_id: &str, message_id: &str) -> Result<Option<Receipt>> {
        self.db
            .prepare_cached(&format!(
                "select {COLUMNS} from message_receipts where thread_id = ?1 and message_id = ?2"
            ))
            .map_err(sql)?
            .query_row(params![thread_id, message_id], receipt)
            .optional()
            .map_err(sql)
    }

    /// The receipt whose turn begins at event `turn_seq` and has not started, or was cut.
    pub(crate) fn receipt_at(&self, thread_id: &str, turn_seq: i64) -> Result<Option<Receipt>> {
        self.db
            .prepare_cached(&format!(
                "select {COLUMNS} from message_receipts where thread_id = ?1 and turn_seq = ?2 \
                 and (state = 'queued' or (state = 'started' and cut = 1))"
            ))
            .map_err(sql)?
            .query_row(params![thread_id, turn_seq], receipt)
            .optional()
            .map_err(sql)
    }

    /// The receipt whose turn `turn_id` is under way (cut or not).
    pub(crate) fn receipt_of_turn(&self, thread_id: &str, turn_id: &str) -> Result<Option<Receipt>> {
        self.db
            .prepare_cached(&format!(
                "select {COLUMNS} from message_receipts where thread_id = ?1 and turn_id = ?2 and state = 'started'"
            ))
            .map_err(sql)?
            .query_row(params![thread_id, turn_id], receipt)
            .optional()
            .map_err(sql)
    }

    /// The input of session `thread_id` whose turn a host stop cut, waiting to resume.
    pub(crate) fn cut_receipt(&self, thread_id: &str) -> Result<Option<Receipt>> {
        self.db
            .prepare_cached(&format!(
                "select {COLUMNS} from message_receipts where thread_id = ?1 and state = 'started' and cut = 1 \
                 order by at limit 1"
            ))
            .map_err(sql)?
            .query_row([thread_id], receipt)
            .optional()
            .map_err(sql)
    }

    /// The sessions with an input whose cut turn waits to resume, each with when its turn was cut.
    pub(crate) fn cut_receipts(&self) -> Result<Vec<(String, i64)>> {
        let mut statement = self
            .db
            .prepare_cached(
                "select thread_id, min(updated_at) from message_receipts where state = 'started' and cut = 1 \
                 group by thread_id",
            )
            .map_err(sql)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<Vec<(String, i64)>>>().map_err(sql)
    }

    /// Input `message_id` is logged at `seq` and waits for its turn. Receipts older than [`KEEP_MS`] are forgotten
    /// first. Run it in the transaction that logs the row.
    pub(crate) fn receipt_queued(&self, thread_id: &str, message_id: &str, seq: i64, at: i64) -> Result<()> {
        self.db
            .execute("delete from message_receipts where at < ?1", [at - KEEP_MS])
            .map_err(sql)?;
        self.db
            .execute(
                "insert into message_receipts (thread_id, message_id, state, turn_seq, at, updated_at) \
                 values (?1, ?2, 'queued', ?3, ?4, ?4)",
                params![thread_id, message_id, seq, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// A turn `turn_id`, begun at event `turn_seq`, carries input `message_id` now.
    pub(crate) fn receipt_started(
        &self,
        thread_id: &str,
        message_id: &str,
        turn_seq: i64,
        turn_id: &str,
        at: i64,
    ) -> Result<()> {
        self.db
            .execute(
                "update message_receipts set state = 'started', turn_seq = ?3, turn_id = ?4, cut = 0, \
                 updated_at = ?5 where thread_id = ?1 and message_id = ?2",
                params![thread_id, message_id, turn_seq, turn_id, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// A host stop cut input `message_id`'s turn: it stays started, and may resume.
    pub(crate) fn receipt_cut(&self, thread_id: &str, message_id: &str, at: i64) -> Result<()> {
        self.db
            .execute(
                "update message_receipts set cut = 1, updated_at = ?3 where thread_id = ?1 and message_id = ?2",
                params![thread_id, message_id, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// Input `message_id`'s last turn ended with `status`; `reason` when it ended without running to its own end.
    pub(crate) fn receipt_ended(
        &self,
        thread_id: &str,
        message_id: &str,
        status: &str,
        reason: Option<&str>,
        at: i64,
    ) -> Result<()> {
        self.db
            .execute(
                "update message_receipts set state = 'ended', cut = 0, status = ?3, reason = ?4, updated_at = ?5 \
                 where thread_id = ?1 and message_id = ?2",
                params![thread_id, message_id, status, reason, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// Input `message_id` never starts, for `reason`: its receipt says so, and one is written when there was none
    /// (an input refused before it arrived), so a later delivery of that id is refused.
    pub(crate) fn receipt_cancelled(&self, thread_id: &str, message_id: &str, reason: &str, at: i64) -> Result<()> {
        self.db
            .execute(
                "insert into message_receipts (thread_id, message_id, state, reason, at, updated_at) \
                 values (?1, ?2, 'cancelled', ?3, ?4, ?4) \
                 on conflict (thread_id, message_id) do update set state = 'cancelled', cut = 0, \
                 reason = excluded.reason, updated_at = excluded.updated_at",
                params![thread_id, message_id, reason, at],
            )
            .map(drop)
            .map_err(sql)
    }
}
