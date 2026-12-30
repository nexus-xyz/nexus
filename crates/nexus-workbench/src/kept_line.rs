//! The person's messages that wait until the person goes on.
//!
//! A message that waits behind a turn is in [`LiveState::turns`](crate::LiveState), and it starts when that turn ends.
//! When something stops the line, its messages leave the run and are kept here: in the store (`queued_turns`), with a
//! `QueueNoticeHold` row that says they wait. So they look the same with an agent that is idle, with none, and after
//! Nexus or the computer restarted.
//!
//! | What happens | The waiting messages |
//! | --- | --- |
//! | The turn ends well | The next one starts. |
//! | The person stops the turn (Stop, Esc) or the agent | Kept, in order. |
//! | The turn fails, or the agent is at its usage limit | Kept, in order. |
//! | The agent's process ends, or Nexus or the computer restarts | Kept, in order. So is one that the agent was given and never took ([`crate::untaken`]). |
//! | An agent or a spend cap stops an automatic turn | The next one starts: the person did not stop it. |
//! | The person sends a new message | It goes first when nothing runs. The kept ones follow it. |
//! | The person presses Resume, or Send now on one | That one goes first. The others follow it. |
//! | Nexus goes on by itself: a crash, a retry, a move to another account, a reset | The kept ones follow that turn. |
//! | The person edits, moves or removes one, or answers a question | Nothing starts. |
//! | Another agent, a schedule or a watched command starts a turn | They stay kept. |
//!
//! A message that the person holds themselves (`Workbench::queue_hold`) follows nothing in this table. It stays until
//! the person ends the hold, saves new words for it, or presses Send now on it. The others go past it. The store has
//! the hold (`queued_turns`), and the log does not: in a log from before that, no kept message counts as held so.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Instant;

use nexus_task::SpawnBoxed;

use crate::driver::Say;
use crate::event::{Image, StoredEvent, WbEvent};
use crate::next_login_line::{HELD, Next};
use crate::{LiveState, Result, SendContext, Turn, TurnPhase, Workbench, next_login_line, queued_delivery};

/// Why the files and the conversation can't go back now: the kept messages were written for what is there.
const KEPT_BEFORE_REVERT: &str = "Messages wait in this session. Send them or remove them first.";
/// Why Resume can't go now. The Continue the session shows goes on with the line.
const AT_THE_LIMIT: &str = "This session is at its plan's usage limit. Its messages go when it continues.";

/// The events that say what waits, in which order and with which words.
const LINE_EVENTS: &[&str] = &["user", "queueEdit", "queueMove"];

/// A message that waits, as the log has it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    pub(crate) seq: i64,
    text: String,
    images: Vec<Image>,
}

/// The messages `held` in the order they go, with the words of their last edit. `events`: the session's
/// [`LINE_EVENTS`] from the first of them on.
fn in_order(events: &[StoredEvent], held: &HashSet<i64>) -> Vec<Kept> {
    let mut line: Vec<Kept> = Vec::new();
    for stored in events {
        match &stored.event {
            WbEvent::User {
                text,
                images,
                from: None,
                ..
            } => line.push(Kept {
                seq: stored.seq,
                text: text.clone(),
                images: images.clone(),
            }),
            WbEvent::QueueEdit { seq, text } => {
                if let Some(kept) = line.iter_mut().find(|kept| kept.seq == *seq) {
                    kept.text = text.clone();
                }
            }
            WbEvent::QueueMove { seq, before } => {
                queued_delivery::move_before(&mut line, *seq, *before, |kept| kept.seq);
            }
            _ => {}
        }
    }
    line.retain(|kept| held.contains(&kept.seq));
    line
}

/// Where message `seq` goes in `line` to have the place that `order` gives it: before the first one that comes after it.
pub(crate) fn place(order: &[i64], line: impl IntoIterator<Item = Option<i64>>, seq: i64) -> Option<usize> {
    let after = order
        .iter()
        .position(|other| *other == seq)
        .map_or(&[][..], |at| &order[at + 1..]);
    line.into_iter()
        .position(|other| other.is_some_and(|other| after.contains(&other)))
}

/// Kept message `kept` as it waits in the run's line. `say`: what the agent reads.
fn waiting_turn(kept: &Kept, id: String, say: Say) -> Turn {
    Turn {
        id,
        phase: TurnPhase::Waiting,
        // A person's message: it can read the saved transcript, as `begin_turn_if` gives it.
        seed_prompt: true,
        started: Instant::now(),
        stopping: false,
        stopped_by_person: false,
        held: Some(say),
        editing: false,
        seq: Some(kept.seq),
        person_input: true,
        person: true,
        setup_authority: None,
        notice: false,
        watch_turn: false,
        started_by_agent: false,
        spontaneous: false,
        parked: true,
        waited: true,
        after_stop: false,
    }
}

impl Workbench {
    /// Every message that the agent is owed, kept or in the run's line, in the order the log gives them.
    pub(crate) fn line_order(&self, thread_id: &str) -> Result<Vec<i64>> {
        let owed = self.reader().owed_messages(thread_id)?;
        let Some(first) = owed.iter().min() else {
            return Ok(Vec::new());
        };
        let events = self
            .reader()
            .events_of_kinds(thread_id, LINE_EVENTS, first - 1, i64::MAX)?;
        Ok(in_order(&events, &owed).into_iter().map(|kept| kept.seq).collect())
    }

    /// Whether a kept message stays because the person holds it.
    pub(crate) fn keeps_a_held_one(&self, thread_id: &str, state: &LiveState) -> Result<bool> {
        let mine = self.reader().held_by_person(thread_id)?;
        Ok(!mine.is_empty()
            && self
                .kept(thread_id, Some(state))?
                .iter()
                .any(|kept| mine.contains(&kept.seq)))
    }

    /// The person holds message `seq`, or no longer. Whether that changed.
    pub(crate) fn hold_message(&self, thread_id: &str, seq: i64, on: bool) -> Result<bool> {
        let changed = self.store().hold_owed(thread_id, seq, on)?;
        if changed {
            // No event says it, and an app that watches the queue shows who holds a message.
            self.inner
                .host
                .moved(crate::session_feed::Moved::Session(thread_id.to_owned()));
        }
        Ok(changed)
    }

    /// The person no longer rewrites kept message `seq`. Between two agents ([`next_login_line`]) what waited for it goes
    /// to the next one. Else it goes on with the line ([`Self::let_go`]).
    pub(crate) fn done_with(&self, thread_id: &str, seq: i64) -> Result<()> {
        if self.live(thread_id).is_some() || !next_login_line::rewrite(self, thread_id, seq, false) {
            return self.let_go(thread_id, seq);
        }
        self.hold_message(thread_id, seq, false)?;
        if self.live(thread_id).is_some() && self.is_kept(thread_id, seq)? {
            // The next agent registered meanwhile, and left the message out of its line while it was held.
            self.hold_message(thread_id, seq, true)?;
            return self.let_go(thread_id, seq);
        }
        next_login_line::send(self, thread_id);
        Ok(())
    }

    /// The person's hold on message `seq` ends. It goes on with the line. Where the line is stopped, it waits with it.
    pub(crate) fn let_go(&self, thread_id: &str, seq: i64) -> Result<()> {
        if !self.hold_message(thread_id, seq, false)? {
            return Ok(());
        }
        let order = self.line_order(thread_id)?;
        let live = self.live(thread_id);
        if let Some(live) = &live {
            let turn_order = live.turn_order();
            let mut state = live.state();
            let Some(kept) = self.goes_alone(thread_id, seq, Some(&state))? else {
                return Ok(());
            };
            if let Some(front) = state.turns.front() {
                if state.done || !state.can_send_input() || front.stopping || front.stopped_by_person {
                    return Ok(());
                }
                let turn = self.line_turn(thread_id, kept);
                let waits = state.turns.iter().map(|turn| turn.seq.filter(|_| turn.held.is_some()));
                let at = place(&order, waits, seq).unwrap_or(state.turns.len());
                state.turns.insert(at, turn);
                drop(state);
                drop(turn_order);
                self.inner
                    .host
                    .moved(crate::session_feed::Moved::Session(thread_id.to_owned()));
                return self.resume_queue(thread_id, live, false);
            }
        } else if self.goes_alone(thread_id, seq, None)?.is_none() {
            return Ok(());
        }
        // Nothing runs. After a turn that ended well, the line had gone on to this message.
        let last = self.reader().turn_mark(thread_id, i64::MAX)?;
        let ended_well = last.is_some_and(|mark| {
            let done = crate::event::TurnStatus::Completed;
            matches!(mark.event, WbEvent::TurnEnd { status, .. } if status == done)
        });
        if ended_well && self.halt(thread_id)?.is_none() {
            return self.send_kept(thread_id, seq);
        }
        Ok(())
    }

    /// Kept message `seq`, unless others wait beside it for the person to go on: then the line is stopped.
    fn goes_alone(&self, thread_id: &str, seq: i64, state: Option<&LiveState>) -> Result<Option<Kept>> {
        let mine = self.reader().held_by_person(thread_id)?;
        let mut line = self.kept(thread_id, state)?;
        line.retain(|kept| !mine.contains(&kept.seq));
        Ok(line.pop().filter(|kept| kept.seq == seq && line.is_empty()))
    }

    /// Kept message `kept` for the run's line, with the words that the agent reads.
    fn line_turn(&self, thread_id: &str, kept: Kept) -> Turn {
        let id = self.unused_turn_id(thread_id, kept.seq);
        let id = id.unwrap_or_else(|| format!("turn_{}", crate::short_id()));
        let words = self.kept_words().remove(&(thread_id.to_owned(), kept.seq));
        let say = words.unwrap_or_else(|| Say::User {
            text: kept.text.clone(),
            images: kept.images.clone(),
        });
        waiting_turn(&kept, id, say)
    }

    /// The kept messages, the next one first. Those that `state`'s run already took back into its line are not kept.
    pub(crate) fn kept(&self, thread_id: &str, state: Option<&LiveState>) -> Result<Vec<Kept>> {
        let mut owed = self.reader().owed_messages(thread_id)?;
        if let Some(state) = state {
            owed.retain(|seq| !state.turns.iter().any(|turn| turn.seq == Some(*seq)));
        }
        // The common case reads no log.
        if owed.is_empty() {
            return Ok(Vec::new());
        }
        let held = self.reader().held_among(thread_id, &owed)?;
        let Some(first) = held.iter().min() else {
            return Ok(Vec::new());
        };
        let events = self
            .reader()
            .events_of_kinds(thread_id, LINE_EVENTS, first - 1, i64::MAX)?;
        Ok(in_order(&events, &held))
    }

    /// Whether message `seq` is kept. It waits for a turn end being recorded, which may keep it.
    pub(crate) fn is_kept(&self, thread_id: &str, seq: i64) -> Result<bool> {
        let live = self.live(thread_id);
        let _order = live.as_ref().map(|live| live.turn_order());
        let state = live.as_ref().map(|live| live.state());
        let kept = self.kept(thread_id, state.as_deref())?;
        Ok(kept.iter().any(|kept| kept.seq == seq))
    }

    /// Keeps messages `seqs`: the log says they wait, and the store owes them to the agent.
    pub(crate) fn keep(&self, thread_id: &str, seqs: &[i64]) -> Result<()> {
        if seqs.is_empty() {
            return Ok(());
        }
        self.append_atomic(|store| {
            let mut rows = Vec::new();
            for &seq in seqs {
                store.owe_turn(thread_id, seq, crate::now_ms())?;
                if !store.is_held(thread_id, seq)? {
                    let hold = WbEvent::QueueNoticeHold { seq, held: true };
                    rows.push(store.append(thread_id, crate::now_ms(), &hold)?);
                }
            }
            Ok(((), rows))
        })
    }

    /// The person stopped the session while message `seq` was on its way to a run: it waits. `say`: what the agent
    /// would have read.
    pub(crate) fn keep_sent(&self, thread_id: &str, seq: i64, say: Say) -> Result<()> {
        if let Say::User { text, images } | Say::Steer { text, images, .. } = say {
            self.kept_words()
                .insert((thread_id.to_owned(), seq), Say::User { text, images });
        }
        self.keep(thread_id, &[seq])
    }

    /// Takes the person's waiting messages out of the run: nothing starts them but the person. The caller logs them
    /// with [`Workbench::keep`].
    pub(crate) fn take_line(&self, thread_id: &str, state: &mut LiveState) -> Vec<i64> {
        let (kept, turns) = std::mem::take(&mut state.turns)
            .into_iter()
            .partition::<Vec<_>, _>(|turn| turn.held.is_some() && turn.person_input && turn.seq.is_some());
        state.turns = turns.into();
        self.remember_words(thread_id, kept.iter());
        kept.iter().filter_map(|turn| turn.seq).collect()
    }

    /// Takes the person's messages out of the line to the agent (`LiveState::unsent`), which has nothing of them: one
    /// sent into the turn, and one whose own turn began and that waits for the last turn's checkpoint. Answers them, and
    /// the id of the turn that one of them began: the caller logs its end. A launch that the Stop cancels keeps its own
    /// (`Workbench::finish`).
    fn take_unsent(&self, thread_id: &str, state: &mut LiveState) -> (Vec<i64>, Option<String>) {
        if !state.spawned {
            return (Vec::new(), None);
        }
        let begins = |turn: &Turn| turn.person_input && turn.held.is_none() && turn.phase == TurnPhase::Waiting;
        let begun = state
            .turns
            .front()
            .filter(|turn| begins(turn))
            .and_then(|turn| turn.seq);
        let mut taken = Vec::new();
        let mut words = self.kept_words();
        let notices = &mut state.steered_notices;
        state.unsent.retain(|input| {
            // Nexus's own notice goes with the next message instead.
            if let Say::Steer {
                text, person: false, ..
            } = &input.say
            {
                notices.take_lined_up(text);
                self.hold_notice(thread_id, text);
                return false;
            }
            let (seq, text, images) = match (input.seq, &input.say) {
                (
                    Some(seq),
                    Say::Steer {
                        text,
                        images,
                        person: true,
                        ..
                    },
                ) => (seq, text, images),
                (Some(seq), Say::User { text, images }) if begun == Some(seq) => (seq, text, images),
                _ => return true,
            };
            let (text, images) = (text.clone(), images.clone());
            words.insert((thread_id.to_owned(), seq), Say::User { text, images });
            // One that was getting a turn of its own is in line twice (`Workbench::start_late_steer`).
            if !taken.contains(&seq) {
                taken.push(seq);
            }
            false
        });
        drop(words);
        for seq in &taken {
            state.steering.remove(seq);
        }
        let opened = begun
            .filter(|seq| taken.contains(seq))
            .and_then(|_| state.turns.pop_front())
            .map(|turn| turn.id);
        if opened.is_some() {
            state.line.release_queued = false;
            state.interrupt_after_release = None;
        }
        state.releasing &= !state.unsent.is_empty();
        state.line.release_queued &= state.releasing;
        (taken, opened)
    }

    /// Remembers what the agent reads for the person's messages in `turns` that wait, for as long as Nexus runs: the
    /// log has only what the person wrote, not what goes around it.
    pub(crate) fn remember_words<'a>(&self, thread_id: &str, turns: impl Iterator<Item = &'a Turn>) {
        let mut words = self.kept_words();
        for turn in turns.filter(|turn| turn.person_input) {
            if let (Some(seq), Some(say)) = (turn.seq, &turn.held) {
                words.insert((thread_id.to_owned(), seq), say.clone());
            }
        }
    }

    /// The session is deleted. A later one with its id (a keyed child) counts its messages from the start again.
    pub(crate) fn forget_words(&self, thread_id: &str) {
        self.kept_words().retain(|(session, _), _| session != thread_id);
    }

    /// The agent could not take message `seq`. A refused one is not owed: the sender has the error, and may
    /// send it again with the same id ([`Self::refuse_owed`]). One that was kept
    /// (`again`) is kept again, and so is one that a shutdown cut.
    pub(crate) fn settle_refused(&self, thread_id: &str, seq: i64, again: bool) {
        let settled = if again || self.shutting_down() {
            self.keep(thread_id, &[seq])
        } else {
            self.refuse_owed(thread_id, seq)
        };
        if let Err(error) = settled {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }

    /// The person stopped the turn: every message that the agent has not received is kept, those behind the turn and
    /// those already in line for the agent. One that no run has yet is held where it is (`next_login_line`). A bot's
    /// conversation keeps nothing: its line is Gateway's inputs, each a turn of its own (`gateway_owned`).
    ///
    /// Whether messages left the run. It shows nothing: see [`Self::stop_line`].
    pub(crate) fn keep_line(&self, thread_id: &str) -> Result<bool> {
        if self.gateway_owned(thread_id) {
            next_login_line::stopped(self, thread_id);
            return Ok(false);
        }
        // Before the look for a run: one that starts meanwhile asks this under the lock it registers with.
        next_login_line::hold(self, thread_id);
        let Some(live) = self.live(thread_id) else {
            return Ok(false);
        };
        let _order = live.turn_order();
        let (kept, opened) = {
            let mut state = live.state();
            // Again, for a run that ended since; and its own, when it stops for a new login.
            state.login.next = None;
            next_login_line::hold(self, thread_id);
            let (mut kept, opened) = self.take_unsent(thread_id, &mut state);
            kept.extend(self.take_line(thread_id, &mut state));
            state.paused = state.turns.front().is_some_and(|turn| turn.held.is_some());
            (kept, opened)
        };
        if kept.is_empty() {
            return Ok(false);
        }
        self.keep(thread_id, &kept)?;
        if let Some(turn_id) = opened {
            self.append_from(
                thread_id,
                &live,
                WbEvent::TurnEnd {
                    turn_id,
                    status: crate::event::TurnStatus::Interrupted,
                    cost_usd: None,
                    duration_ms: 0,
                    error: None,
                    cursor: None,
                },
            )?;
        }
        Ok(true)
    }

    /// [`Self::keep_line`], for a run that goes on without those messages: its status is written. A Stop that also ends
    /// the run does not wait for that: the run's end writes it, and another write can be under way.
    pub(crate) fn stop_line(&self, thread_id: &str) -> Result<()> {
        if !self.keep_line(thread_id)? {
            return Ok(());
        }
        let Some(live) = self.live(thread_id) else {
            return Ok(());
        };
        self.refresh_status(thread_id, &live)?;
        // A notice's turn behind the ones taken out: nothing else would start it, and the halt ends it.
        self.resume_queue(thread_id, &live, false)
    }

    /// Puts the kept messages back in the run's line, as the person goes on. Those the person holds stay kept. So does
    /// an input of Gateway whose cut turn did not resume: the turn that begins now ends it (`bot_turns`). The caller
    /// holds the run's turn order.
    pub(crate) fn take_back_line(&self, thread_id: &str, state: &mut LiveState) -> Result<()> {
        let mine = self.reader().held_by_person(thread_id)?;
        let mut taken = Vec::new();
        let cut = match self.gateway_owned(thread_id) {
            true => self.store().cut_receipt(thread_id)?.and_then(|cut| cut.turn_seq),
            false => None,
        };
        for kept in self.kept(thread_id, Some(state))? {
            if !mine.contains(&kept.seq) && cut != Some(kept.seq) {
                taken.push(kept.seq);
                state.turns.push_back(self.line_turn(thread_id, kept));
            }
        }
        next_login_line::taken(self, thread_id, &taken);
        Ok(())
    }

    /// Takes kept message `seq` for a turn of its own. False when it is not kept any more: another press took it, or a
    /// run took the line back.
    pub(crate) fn take_kept(&self, thread_id: &str, seq: i64) -> Result<bool> {
        let taken = self.append_atomic(|store| {
            if !store.is_held(thread_id, seq)? {
                return Ok((false, Vec::new()));
            }
            store.hold_owed(thread_id, seq, false)?;
            let go = WbEvent::QueueNoticeHold { seq, held: false };
            Ok((true, vec![store.append(thread_id, crate::now_ms(), &go)?]))
        })?;
        self.kept_words().remove(&(thread_id.to_owned(), seq));
        let in_line = self
            .live(thread_id)
            .is_some_and(|live| live.state().turns.iter().any(|turn| turn.seq == Some(seq)));
        Ok(taken && !in_line)
    }

    /// Resume, or Send now on kept message `seq`: it goes as a message sent now does, and the others follow it.
    pub(crate) fn send_kept(&self, thread_id: &str, seq: i64) -> Result<()> {
        self.send_kept_as(thread_id, seq, None)
    }

    /// [`Self::send_kept`], or with `next` the message that goes to an agent on a new login by itself
    /// (`next_login_line`).
    pub(crate) fn send_kept_as(&self, thread_id: &str, seq: i64, next: Option<Next>) -> Result<()> {
        let stops = next_login_line::stops(self, thread_id);
        if self.record(thread_id)?.summary.limited.is_some() {
            return Err(AT_THE_LIMIT.into());
        }
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| crate::queue_races::NOT_WAITING.to_string())?;
        let (this, id) = (self.clone(), thread_id.to_owned());
        runtime.spawn_boxed(async move {
            if let Err(error) = this.give_kept_as(&id, seq, true, next, stops).await
                && error != HELD
            {
                eprintln!("nexus-workbench: {id}: message {seq} could not go: {error}");
                let shown = this.append(
                    &id,
                    WbEvent::Error {
                        text: error,
                        detail: None,
                        code: None,
                    },
                );
                if let Err(error) = shown {
                    eprintln!("nexus-workbench: {id}: {error}");
                }
            }
        });
        Ok(())
    }

    /// Kept message `seq` starts a turn, and the others follow it. `by_person`: they let it go themselves. Nothing when
    /// it is not kept any more. `next`: as [`Self::send_kept_as`] says. `stops`: as it was let go. [`HELD`] when a Stop
    /// came since: it stays kept.
    pub(crate) async fn give_kept_as(
        &self,
        thread_id: &str,
        seq: i64,
        by_person: bool,
        next: Option<Next>,
        stops: u64,
    ) -> Result<()> {
        let Some(kept) = self.kept(thread_id, None)?.into_iter().find(|kept| kept.seq == seq) else {
            return Ok(());
        };
        let words = self.kept_words().get(&(thread_id.to_owned(), seq)).cloned();
        let (text, images) = match words.clone() {
            Some(Say::User { text, images }) => (text, images),
            _ => (kept.text, kept.images),
        };
        let context = SendContext {
            typed_by_person: by_person,
            goes_on: true,
            kept: Some(seq),
            next,
            stops: Some(stops),
            ..SendContext::default()
        };
        let sent = self.send_with(thread_id, &text, images, None, true, context).await;
        if sent.as_ref().is_err_and(|error| error == HELD) {
            // It waits as before, with the words the agent would have read.
            if let Some(words) = words {
                self.kept_words().entry((thread_id.to_owned(), seq)).or_insert(words);
            }
            return sent;
        }
        if let Some(next) = next {
            next_login_line::went(self, thread_id, next);
        }
        sent
    }

    /// The new words of kept message `seq`. Nothing starts.
    pub(crate) fn edit_kept(&self, thread_id: &str, seq: i64, text: &str, added: Vec<Image>) -> Result<()> {
        let kept = self.kept(thread_id, None)?.into_iter().find(|kept| kept.seq == seq);
        let kept = kept.ok_or(crate::queue_races::NOT_WAITING)?;
        {
            let mut words = self.kept_words();
            let say = words.entry((thread_id.to_owned(), seq)).or_insert(Say::User {
                text: String::new(),
                images: kept.images,
            });
            if let Say::User { text: said, images } = say {
                if text.trim().is_empty() && images.is_empty() && added.is_empty() {
                    return Err("The message is empty. Remove it from the queue instead.".into());
                }
                *said = text.into();
                images.extend(added);
            }
        }
        self.release_message(thread_id, seq);
        self.append(thread_id, WbEvent::QueueEdit { seq, text: text.into() })?;
        // The rewrite is saved: it holds the message no longer.
        next_login_line::saved(self, thread_id, seq);
        self.done_with(thread_id, seq)
    }

    /// Moves kept message `seq` before `before`, which may wait in the run's line, or to the end. False when `seq` is
    /// not kept, or `before` does not wait.
    pub(crate) fn move_kept(&self, thread_id: &str, seq: i64, before: Option<i64>) -> Result<bool> {
        if !self.is_kept(thread_id, seq)? {
            return Ok(false);
        }
        if let Some(before) = before
            && !self.waiting_line(thread_id).iter().any(|(waits, _)| *waits == before)
        {
            return Ok(false);
        }
        self.append(thread_id, WbEvent::QueueMove { seq, before })?;
        Ok(true)
    }

    /// Removes kept message `seq`.
    pub(crate) fn cancel_kept(&self, thread_id: &str, seq: i64) -> Result<()> {
        self.kept_words().remove(&(thread_id.to_owned(), seq));
        self.release_message(thread_id, seq);
        self.append(thread_id, WbEvent::QueueCancel { seq })?;
        next_login_line::dropped(self, thread_id, seq);
        Ok(())
    }

    /// Refuses to put the files or the conversation back while messages are kept.
    pub(crate) fn refuse_revert_with_kept(&self, thread_id: &str) -> Result<()> {
        if self.kept(thread_id, None)?.is_empty() {
            Ok(())
        } else {
            Err(KEPT_BEFORE_REVERT.into())
        }
    }

    fn kept_words(&self) -> std::sync::MutexGuard<'_, KeptWords> {
        self.inner.kept_line.words.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// What the agent reads for each kept message, by session and message.
type KeptWords = std::collections::HashMap<(String, i64), Say>;

/// The messages that wait outside a run, for all sessions.
#[derive(Default)]
pub(crate) struct KeptLine {
    words: Mutex<KeptWords>,
    /// What waits for an agent on a new login ([`next_login_line`]).
    pub(crate) next_login: Mutex<next_login_line::Line>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Moves can name a message that already went, and an edit counts wherever the message stands.
    #[test]
    fn the_line_has_its_last_order_and_its_last_words() {
        let rows = json!([
            {"kind": "user", "text": "gone"},
            {"kind": "user", "text": "first"},
            {"kind": "user", "text": "second"},
            {"kind": "queueMove", "seq": 3, "before": 1},
            {"kind": "queueEdit", "seq": 2, "text": "first again"},
            {"kind": "user", "text": "third"},
        ]);
        let events: Vec<StoredEvent> = serde_json::from_value::<Vec<WbEvent>>(rows)
            .expect("events")
            .into_iter()
            .zip(1..)
            .map(|(event, seq)| StoredEvent {
                thread_id: "t".into(),
                seq,
                at: seq,
                event,
            })
            .collect();
        let line = in_order(&events, &HashSet::from([2, 3, 6]));
        let said: Vec<_> = line.iter().map(|kept| (kept.seq, kept.text.as_str())).collect();
        assert_eq!(said, [(3, "second"), (2, "first again"), (6, "third")]);
    }
}
