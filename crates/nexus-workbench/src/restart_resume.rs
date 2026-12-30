//! A turn that a host restart cut resumes once, by itself ([`Config::resume_cut_turns`](crate::Config)): a cloud
//! machine that reboots mid-turn, or a desktop app quit, crashed or updated mid-turn, would otherwise wait for the
//! person to type "continue".
//!
//! A restart ends a cut turn one of two ways. A hard death (OOM, a kernel panic) leaves the session running, and
//! `recover` ends the turn with [`closed_notice`]. A clean stop ends it with [`stop_notice`]: the machine's own
//! shutdown (a reboot, sleep, the pre-stop hook) says the machine stopped, the app quitting says Nexus quit.
//! [`should_resume`] reads the log after any of them and decides. It reads each notice's kind, not its words.
//!
//! The turn goes on with Continue. When the agent has nothing of the turn's message ([`crate::untaken`]), it gets the
//! message instead, and other messages that it lacks follow the turn.
//!
//! An agent process that crashes mid-turn resumes the same way, with the same limits ([`should_resume_crash`]): its
//! turn goes on with Continue, and the person's messages it never read follow as their own turns ([`crate::kept_line`]).
//!
//! Nexus resumes a turn in its own name. The agent reads Continue, and the log keeps the resume's notice in its place
//! (`SendContext::by_nexus`): the transcript never shows a message the person did not write.
//!
//! A resume is work from the moment the start decides it, before its turn begins: it holds the machine's lease
//! ([`crate::lease::Work::Starting`]). A cloud machine's first heartbeat says busy, so Gateway does not sleep the
//! machine that just woke to finish it.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::bot_turns::NOT_RESUMED;
use crate::event::notice::legacy;
use crate::event::{Cut, Decision, NoticeKind, Resumed, StoredEvent, ThreadStatus, TurnStatus, WbEvent};
use crate::next_login_line::HELD;
use crate::store::ThreadRecord;
use crate::{
    ByNexus, CONTINUE, SendContext, UpdateActivity, Workbench, next_login_line, now_ms, sign_in_prompt, untaken,
};
use nexus_task::SpawnBoxed;

/// What `recover` says on a session that was working when the host died.
const CLOSED_NOTICE: &str = "Nexus closed while this session was working.";
/// What the app quitting says on a session it cut mid-turn.
pub(crate) const QUIT_NOTICE: &str = "Stopped when Nexus quit.";
/// What the machine's own shutdown says on a session it cut mid-turn: on a cloud machine Nexus did not quit.
pub(crate) const MACHINE_STOP_NOTICE: &str = "Stopped when this machine shut down.";

/// The notice `recover` writes on a session that was working when the host died.
pub(crate) fn closed_notice() -> WbEvent {
    NoticeKind::Cut { by: Cut::Closed }.notice(CLOSED_NOTICE)
}

/// The notice a clean stop writes on a session it cut mid-turn. `machine`: the machine shut down under the host.
pub(crate) fn stop_notice(machine: bool) -> WbEvent {
    if machine {
        NoticeKind::Cut { by: Cut::MachineStop }.notice(MACHINE_STOP_NOTICE)
    } else {
        NoticeKind::Cut { by: Cut::Quit }.notice(QUIT_NOTICE)
    }
}

/// Which stop cut the turn, when the row says a stop of the host cut it.
fn cut_by(event: &WbEvent) -> Option<Cut> {
    match event.notice_kind() {
        Some(NoticeKind::Cut { by }) => Some(by),
        _ => None,
    }
}

/// The row says that a stop of the host cut the turn before it.
pub(crate) fn is_cut(event: &WbEvent) -> bool {
    cut_by(event).is_some()
}

/// The resume of the turn the log's last stop cut: the machine restarted when the machine's shutdown cut it, else
/// Nexus did.
fn resume_notice(events: &[StoredEvent]) -> WbEvent {
    let last_cut = events.iter().rev().find_map(|stored| cut_by(&stored.event));
    if last_cut == Some(Cut::MachineStop) {
        NoticeKind::Resumed {
            after: Resumed::MachineRestart,
        }
        .notice(MACHINE_RESUME_NOTICE)
    } else {
        NoticeKind::Resumed {
            after: Resumed::Restart,
        }
        .notice(RESUME_NOTICE)
    }
}
/// What the session says when it resumes its turn by itself.
pub(crate) const RESUME_NOTICE: &str = "Nexus restarted; resuming your turn.";
/// What the session says when it resumes a turn that the machine's own shutdown cut ([`MACHINE_STOP_NOTICE`]).
pub(crate) const MACHINE_RESUME_NOTICE: &str = "The machine restarted; resuming your turn.";

/// What the session says when its agent crashed mid-turn and the turn resumes by itself. The exit code goes to the
/// log, not to the person: it tells them nothing they can act on.
pub(crate) fn crash_notice(agent: &str) -> WbEvent {
    NoticeKind::Resumed { after: Resumed::Crash }.notice(format!("{agent} stopped unexpectedly. Resuming your turn."))
}

/// The row says the session resumed by itself: after a restart, or after a crash.
pub(crate) fn is_resume(event: &WbEvent) -> bool {
    event.notice_kind().is_some_and(|kind| kind.resumed())
}

/// A turn cut longer ago than this stays cut: a machine stopped mid-turn and woken days later does not go on alone.
const RESUME_WITHIN: Duration = Duration::from_secs(2 * 60 * 60);
/// A message that the agent never got waits for the person when its turn was cut this long ago at most.
const KEEP_WITHIN: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// No resume this soon after the last one: a resumed turn that kills the machine again does not loop.
const RESUME_COOLDOWN: Duration = Duration::from_secs(10 * 60);
/// At most this many resumes between two of the person's messages.
const MAX_RESUMES: usize = 3;

fn ms(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// Whether the session's last turn, cut by a host restart, resumes now. `halted`: the person stopped or interrupted
/// it (`Halt`), so it never does.
pub(crate) fn should_resume(events: &[StoredEvent], halted: bool, now: i64) -> bool {
    if halted {
        return false;
    }
    let mut ended_interrupted = false;
    let mut cut = false;
    let mut last_work = None;
    // When a clean stop expired an approval the turn waited on.
    let mut expired = None;
    for stored in events {
        match &stored.event {
            WbEvent::TurnEnd { status, .. } => {
                ended_interrupted = *status == TurnStatus::Interrupted;
                cut = false;
            }
            event if cut_by(event).is_some() => {
                cut |= ended_interrupted;
                // A turn that waited for the person's answer was work until the stop: an approval holds the machine
                // ([`crate::lease::Work::Approval`]), so the wait may be long. `recover` writes its expiries at the
                // next start, not at the stop: its turn counts from its last event.
                if let Some(at) = expired.take()
                    && cut_by(event) != Some(Cut::Closed)
                {
                    last_work = Some(at);
                }
            }
            WbEvent::ApprovalResolved {
                decision: Decision::Expired,
                ..
            } => expired = Some(stored.at),
            // Other notices, answered approvals and the like come with the end, not with the agent's work.
            WbEvent::Notice { .. } | WbEvent::ApprovalResolved { .. } => {}
            event => {
                if matches!(event, WbEvent::User { .. } | WbEvent::TurnStart { .. }) {
                    ended_interrupted = false;
                    cut = false;
                    expired = None;
                }
                last_work = Some(stored.at);
            }
        }
    }
    // No agent ran in a start that waits for the person's sign-in: it can wait again, as often as the machine wakes.
    cut && (sign_in_prompt::open(events).is_some()
        || (last_work.is_some_and(|at| now - at <= ms(RESUME_WITHIN)) && resumes_left(events, now)))
}

/// Whether the session's turn, which its agent's crash just cut, resumes now. `halted`: the person stopped or
/// interrupted it (`Halt`), so it never does. The same limits as a restart's resume, counted together: at most
/// [`MAX_RESUMES`] between two of the person's messages, and none within [`RESUME_COOLDOWN`] of the last one. So a
/// resumed turn that crashes again soon shows the crash instead.
pub(crate) fn should_resume_crash(events: &[StoredEvent], halted: bool, now: i64) -> bool {
    !halted && resumes_left(events, now)
}

/// The row says that the person signed the agent in, which a start waited for ([`crate::sign_in_prompt`]).
fn signed_in(event: &WbEvent) -> bool {
    matches!(event, WbEvent::ApprovalResolved { request_id, decision: Decision::Allow, .. }
        if request_id.starts_with(sign_in_prompt::ID))
}

/// Whether the session may resume by itself once more: the resumes since the person's last message are below
/// [`MAX_RESUMES`], and the last one was at least [`RESUME_COOLDOWN`] ago.
fn resumes_left(events: &[StoredEvent], now: i64) -> bool {
    let mut resumes = 0;
    let mut last_resume = None;
    // An older log has a resume's Continue as a `User` row right after its notice: it is not the person's message.
    let mut resume_message_next = false;
    for stored in events {
        match &stored.event {
            event if is_resume(event) => {
                resumes += 1;
                last_resume = Some(stored.at);
                resume_message_next = true;
            }
            WbEvent::User { from: None, text, .. } => {
                if !(std::mem::take(&mut resume_message_next) && legacy::resume_message(text)) {
                    resumes = 0;
                    last_resume = None;
                }
            }
            // The person signed in: what came before was only the wait.
            event if signed_in(event) => {
                resumes = 0;
                last_resume = None;
            }
            _ => resume_message_next = false,
        }
    }
    resumes < MAX_RESUMES && last_resume.is_none_or(|at| now - at >= ms(RESUME_COOLDOWN))
}

/// Which of `owed`, the session's owed messages (seq, when logged), no event in `events` settled. A host that died
/// between a settling event and its table write leaves such a row.
fn still_owed(events: &[StoredEvent], owed: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let settled: HashSet<i64> = events
        .iter()
        .filter_map(|stored| match stored.event {
            WbEvent::QueueCancel { seq } | WbEvent::QueueDelivered { seq } | WbEvent::QueueDropped { seq } => Some(seq),
            _ => None,
        })
        .collect();
    owed.iter().copied().filter(|(seq, _)| !settled.contains(seq)).collect()
}

/// A turn that a restart cut, found and not resumed yet.
pub(crate) struct CutTurn {
    /// Its session.
    id: String,
    /// The session's last event that is not a notice, when the turn was found ([`newest_work`]).
    work: i64,
    /// The person's message that began it, when the agent has none of it ([`crate::untaken`]): it goes again, and there
    /// is nothing to continue.
    message: Option<i64>,
}

/// What a scope's cut turns came to.
#[derive(Default)]
pub(crate) struct Found {
    /// Those that wait: for the host's word ([`Workbench::hold_cut_turns`]), or for the person who ran them.
    turns: Vec<CutTurn>,
    /// The sessions of those that go on now, until Continue is sent.
    going_on: HashSet<String>,
    /// The host's sign-in is not checked yet: nothing goes on.
    held: bool,
    /// The last sign-in whose named person this went on for ([`Workbench::person_named`]).
    named: Option<String>,
}

/// Keeps session `id` in [`Found::going_on`] while it lives.
struct GoingOn {
    workbench: Workbench,
    scope: String,
    id: String,
}

impl Drop for GoingOn {
    fn drop(&mut self) {
        if let Some(found) = self.workbench.found_cut_turns().get_mut(&self.scope) {
            found.going_on.remove(&self.id);
        }
    }
}

/// Whether a turn that a restart cut may still go on by itself ([`Workbench::cut_turn_may_go_on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MayGoOn {
    /// Nothing resumes it.
    No,
    /// It goes on now, or when the host has checked its sign-in.
    Soon,
    /// When the person who ran it is signed in.
    WhenItsPersonIsBack,
}

/// The last event in `events` that a person or an agent brought. What a start writes, notices and holds, is not one.
fn newest_work(events: &[StoredEvent]) -> Option<i64> {
    let mut work = events.iter().rev().filter(|stored| {
        !matches!(
            stored.event,
            WbEvent::Notice { .. } | WbEvent::QueueNoticeHold { .. } | WbEvent::ApprovalResolved { .. }
        )
    });
    work.next().map(|stored| stored.seq)
}

/// Whether a restart may have cut the last turn of `record`'s session: its log says if it did ([`should_resume`]).
fn may_be_cut(record: &ThreadRecord, now: i64) -> bool {
    let summary = &record.summary;
    summary.status == ThreadStatus::Interrupted
        && !summary.dormant()
        && summary.parent_thread_id.is_none()
        && now - summary.updated_at <= ms(RESUME_WITHIN)
}

/// Whether `events` of `record`'s session end in a start that waits for the person's sign-in. It goes on however long the
/// machine slept, for as long as a message is kept.
fn waits_for_sign_in(record: &ThreadRecord, events: &[StoredEvent], now: i64) -> bool {
    may_have_lost_words(record, now)
        && record.summary.parent_thread_id.is_none()
        && sign_in_prompt::open(events).is_some()
}

/// Whether the agent of `record`'s session may lack a message of the turn that a stop of Nexus cut. A machine can sleep
/// for days after it. Older ones stay as they are.
fn may_have_lost_words(record: &ThreadRecord, now: i64) -> bool {
    record.summary.status == ThreadStatus::Interrupted
        && !record.summary.dormant()
        && now - record.summary.updated_at <= ms(KEEP_WITHIN)
}

impl Workbench {
    /// At startup, once sessions are recovered: resumes each top-level session whose turn a restart cut, when
    /// [`should_resume`] says so, with [`Config::resume_cut_turns`](crate::Config) on. The person's messages the agent
    /// was owed are kept ([`crate::kept_line`]): they follow a turn that resumes, and else they wait for the person.
    ///
    /// It reads the sessions of the current scope, once per run for each scope. The app's background service starts with
    /// no sign-in, so its host calls this again when the app hands one over. No session of a scope can start before that,
    /// so every turn it finds cut there was cut by the restart. Those that [`Workbench::hold_cut_turns`] found before go
    /// on now.
    ///
    /// A turn goes on only for the person who ran it ([`crate::work_owner`]). Another person's stays here, for the call
    /// after they sign in again.
    pub fn resume_cut_turns(&self) {
        // Watched commands Nexus closed on sent no notice: their sessions hear it now (`terminal::watch::restart`).
        self.tell_restarted_watches();
        for (turn, going_on) in self.cut_turns(false) {
            self.resume_cut_turn(turn, going_on);
        }
        // The wake-ups an update kept come in this run (`wake::kept`).
        crate::wake::kept::follow_all(self);
        // A Gateway-owned session's cut turn in another scope waits for that scope's pass, until it is too old to
        // resume: then it gets its input's last end (`bot_turns`).
        self.settle_stale_cut_turns(RESUME_WITHIN);
    }

    /// The person of the sign-in `identity` is known: what waited for them goes on, once per sign-in, and not while the
    /// host holds its cut turns ([`Workbench::hold_cut_turns`]).
    pub(crate) fn person_named(&self, identity: &str) {
        let scope = self.config().scope;
        {
            let mut scopes = self.found_cut_turns();
            let found = scopes.get_mut(&scope).filter(|found| !found.held);
            let Some(found) = found.filter(|found| found.named.as_deref() != Some(identity)) else {
                return;
            };
            found.named = Some(identity.to_owned());
        }
        self.resume_cut_turns();
        self.poke_waiting_inboxes();
    }

    /// Finds what [`Workbench::resume_cut_turns`] would resume in the current scope, and leaves it for that call: the
    /// host knows whose sessions these are, but its sign-in is not checked yet. The person can work in them meanwhile,
    /// and a session they worked in does not resume.
    pub fn hold_cut_turns(&self) {
        let _ = self.cut_turns(true);
    }

    fn found_cut_turns(&self) -> std::sync::MutexGuard<'_, HashMap<String, Found>> {
        let scopes = self.inner.resumed_scopes.lock();
        scopes.unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The cut turns of the current scope that go on now, found at the scope's first call and handed out once. The
    /// others stay for a later call: all of them with `hold`.
    fn cut_turns(&self, hold: bool) -> Vec<(CutTurn, GoingOn)> {
        if tokio::runtime::Handle::try_current().is_err() {
            return Vec::new();
        }
        let scope = self.config().scope;
        // Marked first: the scope is looked at once.
        let earlier = {
            let mut scopes = self.found_cut_turns();
            let known = scopes.contains_key(&scope);
            let turns = std::mem::take(&mut scopes.entry(scope.clone()).or_default().turns);
            known.then_some(turns)
        };
        let found = earlier.unwrap_or_else(|| self.find_cut_turns(&scope));
        // Sorted under the lock: a name that arrives now finds the turns that wait for it ([`Self::person_named`]).
        let mut scopes = self.found_cut_turns();
        let (waiting, go_on) = found
            .into_iter()
            .partition(|turn: &CutTurn| hold || crate::work_owner::waits(self, &turn.id));
        let kept = scopes.entry(scope.clone()).or_default();
        kept.turns.extend::<Vec<_>>(waiting);
        kept.held = hold;
        kept.going_on.extend(go_on.iter().map(|turn: &CutTurn| turn.id.clone()));
        go_on
            .into_iter()
            .map(|turn| {
                let going_on = GoingOn {
                    workbench: self.clone(),
                    scope: scope.clone(),
                    id: turn.id.clone(),
                };
                (turn, going_on)
            })
            .collect()
    }

    /// Whether the turn that a restart cut in session `id` may still go on. Ask before you read the session's log: a
    /// turn that went on in between then has its resume there.
    pub(crate) fn cut_turn_may_go_on(&self, id: &str) -> MayGoOn {
        let kept = {
            let scope = self.config().scope;
            let scopes = self.found_cut_turns();
            let found = scopes.get(&scope);
            if found.is_some_and(|found| found.going_on.contains(id)) {
                return MayGoOn::Soon;
            }
            // A scope that nobody looked at yet may still find it.
            found.is_none_or(|found| found.turns.iter().any(|turn| turn.id == id))
        };
        let waits = |record: &ThreadRecord, now| {
            may_have_lost_words(record, now) && sign_in_prompt::left_open(self, id).is_ok_and(|open| open.is_some())
        };
        let may = |record: ThreadRecord| {
            let now = now_ms();
            may_be_cut(&record, now) || waits(&record, now)
        };
        if !kept || !self.record(id).is_ok_and(may) {
            MayGoOn::No
        } else if crate::work_owner::waits(self, id) {
            MayGoOn::WhenItsPersonIsBack
        } else {
            MayGoOn::Soon
        }
    }

    fn find_cut_turns(&self, scope: &str) -> Vec<CutTurn> {
        let resumes = self.config().resume_cut_turns;
        let mut owed: HashMap<String, Vec<(i64, i64)>> = match self.store().owed_turns() {
            Ok(owed) => owed.into_iter().collect(),
            Err(error) => {
                eprintln!("nexus-workbench: could not read the messages owed to agents: {error}");
                HashMap::new()
            }
        };
        let bot_cut: HashSet<String> = self.cut_receipts().into_iter().map(|(id, _)| id).collect();
        let threads = match self.reader().threads(scope) {
            Ok(threads) => threads,
            Err(error) => {
                eprintln!("nexus-workbench: could not read sessions to resume: {error}");
                return Vec::new();
            }
        };
        let now = now_ms();
        let mut cut = Vec::new();
        // This scope's Gateway-owned sessions whose cut turn does not resume. Each gets its input's last end
        // (`bot_turns`); one that resumes is taken over by the resumed turn.
        let mut unresumed = HashSet::new();
        for record in threads {
            let id = record.summary.id.clone();
            if bot_cut.contains(&id) {
                unresumed.insert(id.clone());
            }
            let owed = owed.remove(&id).unwrap_or_default();
            let may_cut = resumes && may_be_cut(&record, now);
            let events = if may_cut || !owed.is_empty() {
                self.reader().events_after(&id, 0)
            } else if may_have_lost_words(&record, now) {
                let page = self.reader().events_page(&id, None, Some(untaken::TAIL));
                page.map(|page| page.events)
            } else {
                continue;
            };
            let Ok(events) = events else {
                continue;
            };
            let mut owed: Vec<i64> = still_owed(&events, &owed).into_iter().map(|(seq, _)| seq).collect();
            let untaken = untaken::after_stop(self, &record, &events, &owed);
            let may_cut = may_cut || (resumes && waits_for_sign_in(&record, &events, now));
            // One that waits for its plan's reset goes on then, not now.
            let may_cut = may_cut && !crate::past_plan::holds(self, &record.summary);
            let work = newest_work(&events).filter(|_| {
                may_cut && !untaken.stays && should_resume(&events, crate::linked::Halt::of(&record).is_some(), now)
            });
            if untaken.unwritten
                && let Err(error) = self.change_at(&id, false, |record| record.native_started = false)
            {
                eprintln!("nexus-workbench: {id}: {error}");
            }
            // Only Gateway sends a bot's conversation its inputs, so none waits for the person: one that no resumed
            // turn takes ends now, dropped (`bot_turns`), and Gateway hears it.
            let gateway_owned = crate::bot_turns::owned(&self.store(), &id).unwrap_or(false);
            let kept = if work.is_none() && gateway_owned {
                self.drop_owed(&id, &owed).map(drop)
            } else {
                let unsure: &[i64] = if gateway_owned { &[] } else { &untaken.unsure };
                owed.extend(untaken.lost.iter().chain(unsure));
                owed.sort_unstable();
                // One that nobody can tell about goes only when the person goes on. The messages that wait follow a
                // turn that resumes, so there it waits as one that the person holds.
                let held = if work.is_some() { unsure } else { &[] };
                let hold = |seq: &i64| self.hold_message(&id, *seq, true).map(drop);
                self.keep(&id, &owed).and_then(|()| held.iter().try_for_each(hold))
            };
            if let Err(error) = kept {
                eprintln!("nexus-workbench: {id}: {error}");
            }
            if let Some(work) = work {
                unresumed.remove(&id);
                let message = untaken.opener;
                cut.push(CutTurn { id, work, message });
            } else {
                sign_in_prompt::close_left(self, &id);
            }
        }
        for id in unresumed {
            self.settle_cut(&id, NOT_RESUMED);
        }
        cut
    }

    /// Resumes `turn`, unless the person worked in its session since it was found, or it is too old by now.
    /// A Gateway-owned session's cut turn that does not resume gets its input's last end (`bot_turns`).
    fn resume_cut_turn(&self, turn: CutTurn, going_on: GoingOn) {
        let CutTurn { id, work, message } = turn;
        let now = now_ms();
        let not_resumed = || {
            sign_in_prompt::close_left(self, &id);
            self.settle_cut(&id, NOT_RESUMED);
        };
        // Counted before the look at the halt: a Stop is found here, or holds the turn while its agent is prepared.
        let stops = next_login_line::stops(self, &id);
        let (Ok(record), Ok(events)) = (self.record(&id), self.reader().events_after(&id, 0)) else {
            return not_resumed();
        };
        let halted = crate::linked::Halt::of(&record).is_some();
        let may_go_on = may_be_cut(&record, now) || waits_for_sign_in(&record, &events, now);
        if !may_go_on || newest_work(&events) != Some(work) || !should_resume(&events, halted, now) {
            return not_resumed();
        }
        // Taken now, not in the task: the host's first status and heartbeat already count the resume as work. Held
        // until the send returns, when the turn's own hold counts it.
        let Ok(starting) = UpdateActivity::begin(self) else {
            return not_resumed();
        };
        // Logged now, before the send waits: a resume after an update sees it at once (`resume_after_update`).
        let notice = match self.append(&id, resume_notice(&events)) {
            Ok(notice) => notice.seq,
            Err(error) => {
                eprintln!("nexus-workbench: {id}: {error}");
                return not_resumed();
            }
        };
        let this = self.clone();
        nexus_task::spawn(async move {
            let sent = match message {
                Some(seq) => this.give_kept_as(&id, seq, false, None, stops).await,
                None => this.continue_by_nexus(&id, ByNexus::Logged(notice), stops).await,
            };
            if let Err(error) = sent {
                this.settle_cut(&id, NOT_RESUMED);
                // The person stopped it: that is no error.
                if error != HELD {
                    eprintln!("nexus-workbench: {id}: the cut turn could not resume: {error}");
                    let _ = this.append(
                        &id,
                        WbEvent::Error {
                            text: "Nexus could not resume the turn.".into(),
                            detail: Some(error.to_string()),
                            code: None,
                        },
                    );
                }
            }
            // Let go once the resume is handed over: its turn holds its own from then.
            drop((starting, going_on));
        });
    }

    /// Whether the top-level session whose agent just crashed mid-turn resumes by itself ([`should_resume_crash`]).
    /// Not a dormant (archived or settled) session, nor one the person halted.
    pub(crate) fn crash_resume_due(&self, thread_id: &str) -> bool {
        let Ok(record) = self.record(thread_id) else {
            return false;
        };
        if record.summary.dormant() || record.summary.parent_thread_id.is_some() {
            return false;
        }
        let Ok(events) = self.reader().events_after(thread_id, 0) else {
            return false;
        };
        should_resume_crash(&events, crate::linked::Halt::of(&record).is_some(), now_ms())
            && !crate::work_owner::waits(self, thread_id)
    }

    /// Continue to the agent of session `thread_id`, in Nexus's name: `row` stands for it in the log. The kept messages
    /// follow its turn ([`crate::kept_line`]). `stops`: the session's Stops when Nexus decided it. [`HELD`] when one came
    /// since: nothing starts.
    pub(crate) async fn continue_by_nexus(&self, thread_id: &str, row: ByNexus, stops: u64) -> crate::Result<()> {
        let context = SendContext {
            by_nexus: Some(row),
            goes_on: true,
            stops: Some(stops),
            ..SendContext::default()
        };
        self.send_with(thread_id, CONTINUE, vec![], None, false, context).await
    }

    /// After the crashed run ended (its notice is in the log at `notice`): Continue resumes the turn under that notice,
    /// and the messages the crashed run never read follow it ([`crate::kept_line`]).
    pub(crate) fn resume_crashed_turn(&self, thread_id: &str, notice: i64) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let this = self.clone();
        let id = thread_id.to_string();
        runtime.spawn_boxed(async move {
            // The person's Stop can land between the crash and this send, or while the agent is prepared.
            let stops = next_login_line::stops(&this, &id);
            if this.halt(&id).is_ok_and(|halt| halt.is_some()) {
                this.settle_cut(&id, NOT_RESUMED);
                return;
            }
            // A message the person sent as the agent died starts a run of its own, and that run resumes the
            // conversation: no Continue then.
            if this.live(&id).is_some_and(|live| !live.state().done) {
                return;
            }
            let sent = this.continue_by_nexus(&id, ByNexus::Logged(notice), stops).await;
            if let Err(error) = sent
                && error != crate::linked::inbox::BUSY
            {
                this.settle_cut(&id, NOT_RESUMED);
                if error == HELD {
                    return;
                }
                eprintln!("nexus-workbench: {id}: the crashed turn could not resume: {error}");
                let shown = this.append(
                    &id,
                    WbEvent::Error {
                        text: "Nexus could not resume the turn.".into(),
                        detail: Some(error.to_string()),
                        code: None,
                    },
                );
                let status = this.change(&id, |record| record.summary.status = ThreadStatus::Error);
                if let Err(error) = shown.and(status) {
                    eprintln!("nexus-workbench: {id}: {error}");
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "restart_resume_tests.rs"]
mod tests;
