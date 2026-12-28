//! Sessions Gateway owns: a bot's one long conversation, where each input Gateway sends (`wb_send`'s `messageId`) is
//! one turn, and Gateway must learn exactly what became of it.
//!
//! For such a session (`thread_owner` = [`OWNER_GATEWAY`], store/bot_turns.rs) the host:
//!
//! - keeps a receipt per input (`queued` → `started` → `ended`, or `cancelled`), written in the transaction that logs
//!   the event it stands for;
//! - marks the input's `User` row and its turn's `TurnStart` and `TurnEnd` with `inputId`, and the `TurnEnd` with
//!   `cut`: true when a host stop cut the turn and it may resume, false on the input's last end. The marks are extra
//!   keys in the stored body, which the history Gateway reads keeps, and which every [`WbEvent`] reader ignores;
//! - gives every input one last end: a cut turn that does not resume, and an input dropped before its turn, get a
//!   settling `TurnEnd` with `cut: false` and a `reason`.
//!
//! Any other session is untouched: no receipt, no mark, no extra event.

use std::sync::Arc;
use std::time::Duration;

use nexus_task::SpawnBoxed;
use serde_json::{Map, Value, json};

use crate::event::{StoredEvent, TurnStatus, WbEvent};
use crate::store::{Receipt, ReceiptState, Store};
use crate::{Result, Workbench, now_ms};

/// `owner` of a session whose inputs only Gateway sends.
pub const OWNER_GATEWAY: &str = "gateway";

/// The hello's feature for a host that runs Gateway's sessions one turn per input: receipts, the turn-scoped stop and
/// fence, and the turn token on the Gateway calls of its own tools. A host advertises it only when its built-in
/// server's Gateway calls can carry the token (the app tools socket is open).
pub const FEATURE: &str = "bot-turns";

/// A send of an input the host already cancelled (it was taken back, dropped, or refused before it arrived).
pub const CANCELLED_REFUSAL: &str = "cancelled: This message was cancelled before it ran, so it is not sent again.";

/// `wb_message_status` on a session Gateway does not own.
pub const NOT_OWNED_REFUSAL: &str = "not_gateway_owned: Only a session Gateway owns keeps message receipts.";

/// Why an input ended without a turn end of its own.
pub(crate) const DROPPED: &str = "dropped";
pub(crate) const NOT_RESUMED: &str = "not_resumed";
/// Why an input was cancelled before it was logged: a halt (an Interrupt or a Stop that named no input), or the
/// session's spend trip.
const HALTED: &str = "halted";
const SPEND: &str = "spend";
const UNKNOWN: &str = "unknown";
/// Why an input's turn failed: the agent's sign-in failed, so the bot's owner must sign it in again.
pub const AGENT_AUTH: &str = "agent_auth";

/// What a turn event says about its input, beyond the event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TurnHint {
    /// A `TurnEnd` here is the input's last.
    #[default]
    None,
    /// A `TurnStart` for the turn that event `seq` began (a `User` row, or a resume's notice). None: the agent began
    /// it by itself.
    Start { seq: Option<i64> },
    /// A `TurnEnd` that a host stop cut: the turn may resume.
    Cut,
    /// A failed `TurnEnd`, the input's last, that failed on the agent's sign-in (`Out::AuthFailed`).
    AuthFailed,
}

fn marks(input_id: &str) -> Map<String, Value> {
    let mut marks = Map::new();
    marks.insert("inputId".into(), json!(input_id));
    marks
}

fn end_marks(input_id: &str, cut: bool, reason: Option<&str>) -> Map<String, Value> {
    let mut marks = marks(input_id);
    marks.insert("cut".into(), json!(cut));
    if let Some(reason) = reason {
        marks.insert("reason".into(), json!(reason));
    }
    marks
}

fn status_text(status: TurnStatus) -> &'static str {
    match status {
        TurnStatus::Completed => "completed",
        TurnStatus::Interrupted => "interrupted",
        TurnStatus::Error => "error",
    }
}

/// Whether Gateway owns session `thread_id`.
pub(crate) fn owned(store: &Store, thread_id: &str) -> Result<bool> {
    Ok(store.thread_owner(thread_id)?.as_deref() == Some(OWNER_GATEWAY))
}

/// Logs the last end of `receipt`'s input, which never ran to an end of its own, for `reason`.
pub(crate) fn settle(store: &Store, thread_id: &str, receipt: &Receipt, reason: &str, at: i64) -> Result<StoredEvent> {
    let event = WbEvent::TurnEnd {
        turn_id: receipt.turn_id.clone().unwrap_or_default(),
        status: TurnStatus::Interrupted,
        cost_usd: None,
        duration_ms: 0,
        error: None,
        cursor: None,
    };
    let row = store.append_marked(
        thread_id,
        at,
        &event,
        &end_marks(&receipt.message_id, false, Some(reason)),
    )?;
    if receipt.state == ReceiptState::Queued {
        store.receipt_cancelled(thread_id, &receipt.message_id, reason, at)?;
    } else {
        store.receipt_ended(thread_id, &receipt.message_id, "interrupted", Some(reason), at)?;
    }
    Ok(row)
}

/// Logs the last end of input `cut`, whose cut turn does not resume. One that was kept to go again (`untaken`) is
/// dropped with it: an input that has its last end never runs.
fn settle_cut_input(store: &Store, thread_id: &str, cut: &Receipt, reason: &str, at: i64) -> Result<Vec<StoredEvent>> {
    let mut rows = Vec::new();
    if let Some(seq) = cut.turn_seq
        && store.settle_turn(thread_id, seq)?
    {
        rows.push(store.append(thread_id, at, &WbEvent::QueueDropped { seq })?);
    }
    rows.push(settle(store, thread_id, cut, reason, at)?);
    Ok(rows)
}

/// Appends `event` to session `thread_id`, with its input's marks and receipt change when Gateway owns the session.
/// The rows written, in order: a settling end the event makes due first, then the event. Run it outside any other
/// store transaction: for a Gateway-owned session's turn event it opens its own.
pub(crate) fn append(
    store: &Store,
    thread_id: &str,
    at: i64,
    event: &WbEvent,
    hint: TurnHint,
) -> Result<Vec<StoredEvent>> {
    let turn_event = matches!(event, WbEvent::TurnStart { .. } | WbEvent::TurnEnd { .. });
    if !turn_event || !owned(store, thread_id)? {
        return Ok(vec![store.append(thread_id, at, event)?]);
    }
    store.atomically(|store| {
        let mut rows = Vec::new();
        let marks = match (event, hint) {
            (WbEvent::TurnStart { turn_id }, TurnHint::Start { seq: Some(seq) }) => {
                let cut = store.cut_receipt(thread_id)?;
                let input = match store.receipt_at(thread_id, seq)? {
                    // Another input begins: the cut turn never resumes.
                    Some(input) => {
                        if let Some(cut) = cut.filter(|cut| cut.message_id != input.message_id) {
                            rows.extend(settle_cut_input(store, thread_id, &cut, NOT_RESUMED, at)?);
                        }
                        Some(input)
                    }
                    // A turn begun by a resume's notice carries the cut turn's input on.
                    None => cut,
                };
                match input {
                    Some(input) => {
                        store.receipt_started(thread_id, &input.message_id, seq, turn_id, at)?;
                        marks(&input.message_id)
                    }
                    None => Map::new(),
                }
            }
            (WbEvent::TurnEnd { turn_id, status, .. }, hint) => match store.receipt_of_turn(thread_id, turn_id)? {
                Some(input) if hint == TurnHint::Cut => {
                    store.receipt_cut(thread_id, &input.message_id, at)?;
                    end_marks(&input.message_id, true, None)
                }
                Some(input) => {
                    let reason = (hint == TurnHint::AuthFailed).then_some(AGENT_AUTH);
                    store.receipt_ended(thread_id, &input.message_id, status_text(*status), reason, at)?;
                    end_marks(&input.message_id, false, reason)
                }
                None => Map::new(),
            },
            _ => Map::new(),
        };
        rows.push(store.append_marked(thread_id, at, event, &marks)?);
        Ok(rows)
    })
}

/// Refuses a send of input `message_id` to session `thread_id` that the host cancelled: before any dedupe answer,
/// since a cancelled input may have been logged once.
pub(crate) fn refuse_cancelled(store: &Store, thread_id: &str, message_id: &str) -> Result<()> {
    match store.receipt(thread_id, message_id)? {
        Some(receipt) if receipt.state == ReceiptState::Cancelled => Err(CANCELLED_REFUSAL.into()),
        _ => Ok(()),
    }
}

/// Logs `user`, input `message_id`'s `User` row, in session `thread_id`: marked, with its receipt `queued`, when
/// Gateway owns the session. Run it in the transaction that logs the row ([`Workbench::log_person`]).
pub(crate) fn log_user(
    store: &Store,
    thread_id: &str,
    message_id: Option<&str>,
    user: &WbEvent,
) -> Result<StoredEvent> {
    let gateway = match message_id {
        Some(id) if owned(store, thread_id)? => Some(id),
        _ => None,
    };
    let Some(id) = gateway else {
        return store.append(thread_id, now_ms(), user);
    };
    let row = store.append_marked(thread_id, now_ms(), user, &marks(id))?;
    store.receipt_queued(thread_id, id, row.seq, row.at)?;
    Ok(row)
}

/// Dropped inputs of a Gateway-owned session: each still-queued input logged at one of `seqs` is cancelled, with a
/// settling end. Run it in the transaction that logs the drops.
pub(crate) fn settle_dropped(store: &Store, thread_id: &str, seqs: &[i64], at: i64) -> Result<Vec<StoredEvent>> {
    if !owned(store, thread_id)? {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    for &seq in seqs {
        if let Some(input) = store
            .receipt_at(thread_id, seq)?
            .filter(|input| input.state == ReceiptState::Queued)
        {
            rows.push(settle(store, thread_id, &input, DROPPED, at)?);
        }
    }
    Ok(rows)
}

impl Workbench {
    /// Refuses a send of input `message_id` to session `thread_id` when the host cancelled that input.
    pub(crate) fn refuse_cancelled(&self, thread_id: &str, message_id: &str) -> Result<()> {
        refuse_cancelled(&self.store(), thread_id, message_id)
    }

    /// Cancels input `message_id` of Gateway-owned session `thread_id` before it is logged when a halt or a spend trip
    /// came since the last input: its receipt is `cancelled` with the reason, beside a settling `TurnEnd`, and the send
    /// is refused. The halt or trip goes with it, so only this input is cancelled. A repeat of an input the host
    /// already has is left to the dedupe and changes nothing.
    pub(crate) fn cancel_if_stopped(&self, thread_id: &str, message_id: &str) -> Result<()> {
        let store = self.store();
        if store.receipt(thread_id, message_id)?.is_some() || store.sent_seq(thread_id, message_id)?.is_some() {
            return Ok(());
        }
        drop(store);
        let reason = if self.take_halt(thread_id)? {
            HALTED
        } else if self.take_trip(thread_id) {
            SPEND
        } else {
            return Ok(());
        };
        self.append_atomic(|store| {
            let at = now_ms();
            store.receipt_cancelled(thread_id, message_id, reason, at)?;
            let end = WbEvent::TurnEnd {
                turn_id: String::new(),
                status: TurnStatus::Interrupted,
                cost_usd: None,
                duration_ms: 0,
                error: None,
                cursor: None,
            };
            let row = store.append_marked(thread_id, at, &end, &end_marks(message_id, false, Some(reason)))?;
            Ok(((), vec![row]))
        })?;
        Err(format!(
            "cancelled: This message came after the bot was {reason_text}, so it did not run.",
            reason_text = if reason == HALTED {
                "stopped"
            } else {
                "over its spend cap"
            }
        ))
    }

    /// The cut turn of session `thread_id` does not resume: its input gets its last end, for `reason`.
    pub(crate) fn settle_cut(&self, thread_id: &str, reason: &str) {
        let settled = self.append_atomic(|store| match store.cut_receipt(thread_id)? {
            Some(cut) => Ok(((), settle_cut_input(store, thread_id, &cut, reason, now_ms())?)),
            None => Ok(((), Vec::new())),
        });
        if let Err(error) = settled {
            eprintln!("nexus-workbench: {thread_id}: settling a cut turn: {error}");
        }
    }

    /// The sessions with a cut turn waiting to resume, each with when its turn was cut.
    pub(crate) fn cut_receipts(&self) -> Vec<(String, i64)> {
        self.store().cut_receipts().unwrap_or_else(|error| {
            eprintln!("nexus-workbench: could not read cut turns: {error}");
            Vec::new()
        })
    }

    /// Settles each cut turn, in any scope, that was cut longer than `within` ago: no pass resumes it any more, and a
    /// turn of a scope the host never enters again would otherwise wait for its last end forever. Looks again when the
    /// next one comes due.
    pub(crate) fn settle_stale_cut_turns(&self, within: Duration) {
        let now = now_ms();
        let within_ms = i64::try_from(within.as_millis()).unwrap_or(i64::MAX);
        let mut next: Option<i64> = None;
        for (thread_id, cut_at) in self.cut_receipts() {
            let due = cut_at.saturating_add(within_ms);
            if due <= now {
                self.settle_cut(&thread_id, NOT_RESUMED);
            } else {
                next = Some(next.map_or(due, |next| next.min(due)));
            }
        }
        let (Some(due), Ok(runtime)) = (next, tokio::runtime::Handle::try_current()) else {
            return;
        };
        let wait = Duration::from_millis(u64::try_from(due - now).unwrap_or(0));
        let weak = Arc::downgrade(&self.inner);
        runtime.spawn_boxed(async move {
            tokio::time::sleep(wait).await;
            if let Some(inner) = weak.upgrade() {
                Workbench { inner }.settle_stale_cut_turns(within);
            }
        });
    }

    /// `wb_message_status`: where input `message_id` of Gateway-owned session `thread_id` stands. With
    /// `cancel_if_unknown`, an input the host never logged is cancelled in the same transaction, so a later delivery
    /// of it is refused: Gateway's proof that it never ran.
    pub fn input_status(&self, thread_id: &str, message_id: &str, cancel_if_unknown: bool) -> Result<Value> {
        self.append_atomic(|store| {
            if !owned(store, thread_id)? {
                return Err(NOT_OWNED_REFUSAL.into());
            }
            let receipt = match store.receipt(thread_id, message_id)? {
                None if cancel_if_unknown => {
                    store.receipt_cancelled(thread_id, message_id, UNKNOWN, now_ms())?;
                    store.receipt(thread_id, message_id)?
                }
                receipt => receipt,
            };
            Ok((status_answer(receipt.as_ref()), Vec::new()))
        })
    }
}

/// `wb_message_status`'s answer for `receipt`.
fn status_answer(receipt: Option<&Receipt>) -> Value {
    let Some(receipt) = receipt else {
        return json!({ "state": UNKNOWN });
    };
    let state = match receipt.state {
        ReceiptState::Queued => "queued",
        ReceiptState::Started => "accepted",
        ReceiptState::Ended => "ended",
        ReceiptState::Cancelled => "cancelled",
    };
    let mut answer = json!({ "state": state });
    for (key, value) in [
        ("turnId", receipt.turn_id.as_deref()),
        ("status", receipt.status.as_deref()),
        ("reason", receipt.reason.as_deref()),
    ] {
        if let Some(value) = value {
            answer[key] = json!(value);
        }
    }
    if receipt.cut {
        answer["cut"] = json!(true);
    }
    answer
}
