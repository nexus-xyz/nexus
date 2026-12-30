//! Wake-ups that an update of Nexus does not lose. A wake-up lives in its agent's process, and an update stops that
//! process. An agent that works in a loop sets a new one in each turn, so an update that waited for them could wait for
//! days. The update stops the idle agent instead, and Nexus takes the wake-up over:
//! - The stopping Nexus writes it to the session's log, as a notice ([`WakeupStep::Waits`]).
//! - The next Nexus finds it there. At its time it starts the agent with what the wake-up was to say, in its own name
//!   and with the session's own model and permission mode.
//!
//! It comes once. The turn's `TurnStart` row takes it: that one write starts the turn and ends the wait, so neither a
//! second update nor a crash can start it again. Until that row is written no agent has read anything.
//!
//! While another person or organization is signed in, it waits for its own.
//!
//! It does not come when a message came first, when the session was stopped, archived or settled, or when its time is
//! long past ([`super::Timing::late`]): the log then says so. A wake-up the agent sets anew replaces it. A plain quit
//! keeps none, as before.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use nexus_task::SpawnBoxed;
use serde_json::Value;

use super::{Lost, Pending, TOOL, local_clock, lost_notice};
use crate::event::notice::{WakeupNotice, WakeupStep};
use crate::event::{NoticeKind, StoredEvent, Wake, WbEvent};
use crate::lease::{Claim, wake_claim};
use crate::linked::{Halt, inbox};
use crate::next_login_line::HELD;
use crate::store::ThreadRecord;
use crate::{ByNexus, CONTINUE, Live, SendContext, StopReason, Workbench, now_ms};

/// How often a kept wake-up looks at its session. Short, so a computer that slept notices the time soon.
const LOOK: Duration = Duration::from_secs(2);
/// How many of a session's last rows a start reads. The wait is the last row of an idle session, or close to it.
const TAIL: i64 = 12;

/// A session's kept wake-up, and the row that says it waits.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    seq: i64,
    notice: WakeupNotice,
}

/// The kept wake-ups of the sessions, by session id.
#[derive(Default)]
pub(crate) struct KeptWakes {
    /// The stop under way is an update's.
    updating: AtomicBool,
    wakes: Mutex<HashMap<String, Kept>>,
}

impl KeptWakes {
    /// Nexus stops now. `updating`: for its own update.
    pub(crate) fn stopping(&self, updating: bool) {
        self.updating.store(updating, Ordering::SeqCst);
    }

    fn wakes(&self) -> MutexGuard<'_, HashMap<String, Kept>> {
        self.wakes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// What a kept wake-up does next.
#[derive(Debug, PartialEq)]
enum Next {
    /// It is over: nothing follows it any more.
    Over,
    Wait(Duration),
    /// Its time came. The row that says so, when an earlier start wrote it and got no further.
    Start(Kept, Option<i64>),
}

/// The kept wake-up that waits at the end of `events`, the last rows of session `session`.
fn waiting(session: &str, events: &[StoredEvent]) -> Option<Kept> {
    let (at, kept) = events.iter().enumerate().rev().find_map(|(at, stored)| {
        let notice = step(&stored.event).filter(|notice| notice.step == WakeupStep::Waits)?;
        let seq = stored.seq;
        (notice.session == session).then_some((at, Kept { seq, notice }))
    })?;
    (!taken(&events[at + 1..])).then_some(kept)
}

fn step(event: &WbEvent) -> Option<WakeupNotice> {
    match event.notice_kind() {
        Some(NoticeKind::Wakeup(notice)) => Some(notice),
        _ => None,
    }
}

/// The row, in `after`, that says the wake-up's time came.
fn starts(after: &[StoredEvent]) -> Option<usize> {
    after
        .iter()
        .position(|stored| step(&stored.event).is_some_and(|notice| notice.step == WakeupStep::Starts))
}

/// Whether the rows after a wait ended it: its turn started, the log said it will not come, or the agent made another
/// wake-up call.
fn taken(after: &[StoredEvent]) -> bool {
    let turned = starts(after).is_some_and(|at| {
        after[at..]
            .iter()
            .any(|stored| matches!(stored.event, WbEvent::TurnStart { .. }))
    });
    turned
        || after.iter().any(|stored| match &stored.event {
            WbEvent::Tool { name, parent: None, .. } => name == TOOL,
            event => step(event).is_some_and(|notice| notice.step == WakeupStep::Ended),
        })
}

/// What the agent is told at its wake-up: the prompt of the call that set it (`input`). Claude Code puts its own text
/// in the place of a marker (`<<autonomous-loop>>`), and only for a wake-up of its own. The agent gets Continue and the
/// wake-up's reason then, and also when the call had no prompt.
fn prompt(input: Option<&Value>, reason: &str) -> String {
    let asked = input
        .and_then(|input| input.get("prompt"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let marker = asked.starts_with("<<") && asked.ends_with(">>");
    match (asked.is_empty() || marker, reason) {
        (false, _) => asked.to_string(),
        (true, "") => CONTINUE.to_string(),
        (true, reason) => format!("{CONTINUE}\n\nYou set a wake-up for now. Its reason: {reason}"),
    }
}

/// Whether the stop under way keeps wake-ups for the next Nexus: an update's, where the next one goes on by itself
/// ([`crate::Config::resume_cut_turns`]).
pub(crate) fn keeps(wb: &Workbench) -> bool {
    wb.config().resume_cut_turns && wb.inner.kept_wakes.updating.load(Ordering::SeqCst)
}

/// An update stopped the idle agent of session `thread_id`, with a wake-up set: the log says that it comes later.
pub(crate) fn keep(wb: &Workbench, thread_id: &str, live: &Live, pending: Pending) {
    let notice = WakeupNotice {
        session: thread_id.to_string(),
        call: pending.call_id,
        wake: pending.wake,
        step: WakeupStep::Waits,
    };
    match wb.append_from(thread_id, live, waits_row(&notice)) {
        Ok(row) => follow(wb, thread_id, Kept { seq: row.seq, notice }),
        Err(error) => eprintln!("nexus-workbench: {thread_id}: {error}"),
    }
}

/// The agent of session `thread_id` made a wake-up call: only that one counts now.
pub(crate) fn replace(wb: &Workbench, thread_id: &str) {
    wb.inner.kept_wakes.wakes().remove(thread_id);
}

pub(crate) fn wake_of(wb: &Workbench, thread_id: &str) -> Option<Wake> {
    let wakes = wb.inner.kept_wakes.wakes();
    wakes.get(thread_id).map(|kept| kept.notice.wake.clone())
}

/// What the kept wake-ups hold: the machine against a sleep, and Nexus against its idle stop. Everyone who uses the
/// computer reads this, so one that waits for its own person names no session and none of its words.
pub(crate) fn claims(wb: &Workbench) -> Vec<Claim> {
    let (now, grace) = (now_ms(), wb.config().wake_timing.grace);
    // Copied: the store is asked whose each one is.
    let wakes = wb.inner.kept_wakes.wakes().clone();
    let claim = |(id, kept): (String, Kept)| {
        let mut claim = wake_claim(&id, &kept.notice.wake, now, grace)?;
        let record = wb.reader().thread(&id).ok().flatten();
        if !record.is_some_and(|record| of_the_signed_in(wb, &record)) {
            claim.thread.clear();
            claim.title.clear();
        }
        Some(claim)
    };
    wakes.into_iter().filter_map(claim).collect()
}

/// Finds the wake-ups that an update kept in the current scope, and follows each until it comes. A second call finds
/// only what is not followed yet.
pub(crate) fn follow_all(wb: &Workbench) {
    let config = wb.config();
    if !config.resume_cut_turns {
        return;
    }
    let threads = match wb.reader().threads(&config.scope) {
        Ok(threads) => threads,
        Err(error) => {
            eprintln!("nexus-workbench: could not read the sessions' wake-ups: {error}");
            return;
        }
    };
    for record in threads.iter().filter(|record| !record.summary.dormant()) {
        let id = record.summary.id.as_str();
        let rows = wb.reader().last_events(id, TAIL);
        if let Some(kept) = rows.ok().and_then(|rows| waiting(id, &rows))
            && !wb.inner.kept_wakes.wakes().contains_key(id)
        {
            follow(wb, id, kept);
            show(wb, id);
        }
    }
}

/// Nexus stops now, with no agent running for these wake-ups. A plain quit loses them, and the log says so. An
/// update keeps them once more: one whose row is far back in its log by now is written again, where the next Nexus
/// looks.
pub(crate) fn stop_all(wb: &Workbench) {
    let kept: Vec<_> = wb.inner.kept_wakes.wakes().clone().into_iter().collect();
    for (id, kept) in kept {
        if !keeps(wb) {
            lose(wb, &id, &kept, Lost::Ended(Some(StopReason::Quit)));
            continue;
        }
        let rows = wb.reader().last_events(&id, TAIL);
        if rows.is_ok_and(|rows| waiting(&id, &rows).is_none())
            && wb
                .reader()
                .events_after(&id, kept.seq)
                .is_ok_and(|after| !taken(&after))
            && let Err(error) = wb.append(&id, waits_row(&kept.notice))
        {
            eprintln!("nexus-workbench: {id}: {error}");
        }
    }
}

/// Holds the wake-up until it is over. Without Tokio nothing can start it: the next Nexus finds it in the log.
fn follow(wb: &Workbench, thread_id: &str, kept: Kept) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let (id, seq) = (thread_id.to_string(), kept.seq);
    wb.inner.kept_wakes.wakes().insert(id.clone(), kept);
    let inner = std::sync::Arc::downgrade(&wb.inner);
    runtime.spawn_boxed(async move {
        while let Some(inner) = inner.upgrade() {
            let this = Workbench { inner };
            let wait = match next(&this, &id, seq) {
                Next::Over => return,
                Next::Wait(wait) => wait,
                Next::Start(kept, row) => match start(&this, &id, kept, row).await {
                    true => return,
                    false => LOOK,
                },
            };
            drop(this);
            tokio::time::sleep(wait).await;
        }
    });
}

/// What the wake-up kept at row `seq` does now. One that is over is let go here, with a line that says why.
fn next(wb: &Workbench, id: &str, seq: i64) -> Next {
    let found = wb.inner.kept_wakes.wakes().get(id).cloned();
    let Some(kept) = found.filter(|kept| kept.seq == seq) else {
        return Next::Over;
    };
    // Its next Nexus starts it. An update that is called off comes back here.
    if wb.shutting_down() {
        return Next::Wait(LOOK);
    }
    let (Ok(record), Ok(after)) = (wb.reader().thread(id), wb.reader().events_after(id, seq)) else {
        return Next::Wait(LOOK);
    };
    let Some(record) = record else {
        replace(wb, id);
        return Next::Over;
    };
    if taken(&after) {
        replace(wb, id);
        show(wb, id);
        return Next::Over;
    }
    let (now, at) = (now_ms(), kept.notice.wake.at);
    let written = after
        .iter()
        .any(|stored| matches!(stored.event, WbEvent::User { from: None, .. }));
    let late = i64::try_from(wb.config().wake_timing.late.as_millis()).unwrap_or(i64::MAX);
    let lost = if written {
        Some(Lost::Written)
    } else if Halt::of(&record).is_some() {
        Some(Lost::Ended(Some(StopReason::Stop)))
    } else if record.summary.dormant() {
        Some(Lost::Dormant)
    } else {
        (now > at.saturating_add(late)).then_some(Lost::Late)
    };
    if let Some(lost) = lost {
        lose(wb, id, &kept, lost);
        return Next::Over;
    }
    if now < at {
        let left = Duration::from_millis(u64::try_from(at - now).unwrap_or_default());
        return Next::Wait(left.min(LOOK));
    }
    // A session of another person or organization waits until its own person is back. A turn under way delays the
    // wake-up, as the agent's own process would.
    let working = wb.live(id).is_some_and(|live| !live.state().idle());
    if working || !of_the_signed_in(wb, &record) || wb.admission_closed().is_some() {
        return Next::Wait(LOOK);
    }
    let row = starts(&after).map(|at| after[at].seq);
    Next::Start(kept, row)
}

/// Whether the session is of the organization that is open now, or of one the person switched away from whose runs go
/// on, and its work goes on by itself for the person signed in.
fn of_the_signed_in(wb: &Workbench, record: &ThreadRecord) -> bool {
    crate::sign_ins::in_run_scope(wb, &record.scope) && !crate::work_owner::waits(wb, &record.summary.id)
}

/// Whether the session is of the person who is signed in now, or of no account. Two people of one organization can use
/// the same computer, one after the other. A session that never ran signed in is nobody else's.
pub(crate) fn of_nobody_else(wb: &Workbench, record: &ThreadRecord) -> bool {
    let id = &record.summary.id;
    match wb.reader().owner_identity(id, &record.scope) {
        Ok(Some(_)) => wb.peer_owned(id).unwrap_or(false),
        Ok(None) => !matches!(wb.synced_for_me(id), Ok(Some(false)) | Err(_)),
        Err(_) => false,
    }
}

/// Starts the agent at its wake-up. `row`: the notice of an earlier try. False when it must try again.
async fn start(wb: &Workbench, id: &str, kept: Kept, row: Option<i64>) -> bool {
    let WakeupNotice { call, wake, .. } = &kept.notice;
    let input = wb.reader().events_after(id, 0).ok().and_then(|events| {
        events.into_iter().rev().find_map(|stored| match stored.event {
            WbEvent::Tool { id, input, .. } if id == *call => Some(input),
            _ => None,
        })
    });
    let text = prompt(input.as_ref(), &wake.reason);
    let row = row.map_or_else(|| ByNexus::Notice(Box::new(starts_row(&kept.notice))), ByNexus::Logged);
    let context = SendContext {
        by_nexus: Some(row),
        ..SendContext::default()
    };
    let Err(error) = wb.send_with(id, &text, vec![], None, false, context).await else {
        replace(wb, id);
        show(wb, id);
        return true;
    };
    // Another turn or a stop of Nexus came between: the wake-up waits. Every other look says what else holds it, such
    // as the person's Stop.
    if [inbox::BUSY, inbox::NOT_QUEUED, HELD].contains(&error.as_str())
        || wb.shutting_down()
        || wb.admission_closed().is_some()
    {
        return false;
    }
    eprintln!("nexus-workbench: {id}: the wake-up could not start the agent: {error}");
    // The turn's own rows say what became of a start that got that far.
    let after = wb.reader().events_after(id, kept.seq).unwrap_or_default();
    if taken(&after) {
        replace(wb, id);
        show(wb, id);
    } else {
        lose(wb, id, &kept, Lost::Refused);
    }
    true
}

/// The wake-up will not come: the log says why, and the session shows it no more.
fn lose(wb: &Workbench, id: &str, kept: &Kept, lost: Lost) {
    let notice = WakeupNotice {
        step: WakeupStep::Ended,
        ..kept.notice.clone()
    };
    let row = NoticeKind::Wakeup(notice).notice(lost_notice(kept.notice.wake.at, lost, local_clock));
    if let Err(error) = wb.append(id, row) {
        eprintln!("nexus-workbench: {id}: {error}");
    }
    replace(wb, id);
    show(wb, id);
}

/// The session shows its wake-up, or shows it no more. That is no activity of the session.
fn show(wb: &Workbench, id: &str) {
    if let Err(error) = wb.change_at(id, false, |_| {}) {
        eprintln!("nexus-workbench: {id}: {error}");
    }
}

fn waits_row(notice: &WakeupNotice) -> WbEvent {
    let time = local_clock(notice.wake.at);
    NoticeKind::Wakeup(notice.clone()).notice(format!(
        "Nexus is updating. The wake-up the agent set for {time} comes after the update."
    ))
}

fn starts_row(notice: &WakeupNotice) -> WbEvent {
    let time = local_clock(notice.wake.at);
    let notice = WakeupNotice {
        step: WakeupStep::Starts,
        ..notice.clone()
    };
    NoticeKind::Wakeup(notice).notice(format!("The agent goes on now: it set a wake-up for {time}."))
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
