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
//! | The agent's process ends, or Nexus or the computer restarts | Kept, in order. |
//! | An agent or a spend cap stops an automatic turn | The next one starts: the person did not stop it. |
//! | The person sends a new message | It goes first when nothing runs. The kept ones follow it. |
//! | The person presses Resume, or Send now on one | That one goes first. The others follow it. |
//! | Nexus goes on by itself: a crash, a retry, a move to another account, a reset | The kept ones follow that turn. |
//! | The person edits, moves or removes one, or answers a question | Nothing starts. |
//! | Another agent, a schedule or a watched command starts a turn | They stay kept. |

use std::collections::HashSet;
use std::time::Instant;

use nexus_task::SpawnBoxed;

use crate::driver::Say;
use crate::event::{Image, StoredEvent, WbEvent};
use crate::{LiveState, Result, SendContext, Turn, TurnPhase, Workbench, queued_delivery};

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

impl Workbench {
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

    /// The agent could not take message `seq`. A refused one is not owed: the sender has the error. One that was kept
    /// (`again`) is kept again, and so is one that a shutdown cut.
    pub(crate) fn settle_refused(&self, thread_id: &str, seq: i64, again: bool) {
        let settled = if again || self.shutting_down() {
            self.keep(thread_id, &[seq])
        } else {
            self.drop_owed(thread_id, &[seq]).map(|_| ())
        };
        if let Err(error) = settled {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }

    /// The person stopped the turn: what waits behind it is kept, and so is a message that was about to start. A bot's
    /// conversation keeps nothing: its line is Gateway's inputs, each a turn of its own (`gateway_owned`).
    pub(crate) fn keep_line(&self, thread_id: &str) -> Result<()> {
        if self.gateway_owned(thread_id) {
            return Ok(());
        }
        let Some(live) = self.live(thread_id) else {
            return Ok(());
        };
        let _order = live.turn_order();
        let (kept, opened) = {
            let mut state = live.state();
            let opened = close_unread(&mut state);
            let kept = self.take_line(thread_id, &mut state);
            state.paused &= !state.turns.is_empty();
            (kept, opened)
        };
        if kept.is_empty() {
            return Ok(());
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
        self.refresh_status(thread_id, &live)
    }

    /// Puts the kept messages back in the run's line, as the person goes on. The caller holds the run's turn order.
    pub(crate) fn take_back_line(&self, thread_id: &str, state: &mut LiveState) -> Result<()> {
        for kept in self.kept(thread_id, Some(state))? {
            let id = self.unused_turn_id(thread_id, kept.seq);
            let words = self.kept_words().remove(&(thread_id.to_owned(), kept.seq));
            let say = words.unwrap_or(Say::User {
                text: kept.text,
                images: kept.images,
            });
            state.turns.push_back(Turn {
                id: id.unwrap_or_else(|| format!("turn_{}", crate::short_id())),
                phase: TurnPhase::Waiting,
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
            });
        }
        Ok(())
    }

    /// Takes kept message `seq` for a turn of its own. False when it is not kept any more: another press took it, or a
    /// run took the line back.
    pub(crate) fn take_kept(&self, thread_id: &str, seq: i64) -> Result<bool> {
        let taken = self.append_atomic(|store| {
            if !store.is_held(thread_id, seq)? {
                return Ok((false, Vec::new()));
            }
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
        if self.record(thread_id)?.summary.limited.is_some() {
            return Err(AT_THE_LIMIT.into());
        }
        let Some(kept) = self.kept(thread_id, None)?.into_iter().find(|kept| kept.seq == seq) else {
            return Ok(());
        };
        let words = self.kept_words().get(&(thread_id.to_owned(), seq)).cloned();
        let (text, images) = match words {
            Some(Say::User { text, images }) => (text, images),
            _ => (kept.text, kept.images),
        };
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| crate::queue_races::NOT_WAITING.to_string())?;
        let (this, id) = (self.clone(), thread_id.to_owned());
        runtime.spawn_boxed(async move {
            let context = SendContext {
                typed_by_person: true,
                kept: Some(seq),
                ..SendContext::default()
            };
            if let Err(error) = this.send_with(&id, &text, images, None, true, context).await {
                eprintln!("nexus-workbench: {id}: message {seq} could not go: {error}");
                let shown = this.append(
                    &id,
                    WbEvent::Error {
                        text: error,
                        detail: None,
                    },
                );
                if let Err(error) = shown {
                    eprintln!("nexus-workbench: {id}: {error}");
                }
            }
        });
        Ok(())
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
        Ok(())
    }

    /// Moves kept message `seq` before `before`, or to the end. False when either is not kept.
    pub(crate) fn move_kept(&self, thread_id: &str, seq: i64, before: Option<i64>) -> Result<bool> {
        for seq in [Some(seq), before].into_iter().flatten() {
            if !self.is_kept(thread_id, seq)? {
                return Ok(false);
            }
        }
        self.append(thread_id, WbEvent::QueueMove { seq, before })?;
        Ok(true)
    }

    /// Removes kept message `seq`.
    pub(crate) fn cancel_kept(&self, thread_id: &str, seq: i64) -> Result<()> {
        self.kept_words().remove(&(thread_id.to_owned(), seq));
        self.release_message(thread_id, seq);
        self.append(thread_id, WbEvent::QueueCancel { seq })?;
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
        self.inner.kept_words.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// What the agent reads for each kept message, by session and message.
pub(crate) type KeptWords = std::collections::HashMap<(String, i64), Say>;

/// A queued message whose turn began, and which still waits for the last turn's checkpoint, waits in the line again:
/// the agent has nothing of it. Answers its turn's id.
fn close_unread(state: &mut LiveState) -> Option<String> {
    if !(state.spawned && state.releasing && state.release_queued && state.unsent.len() == 1) {
        return None;
    }
    let turn = state
        .turns
        .front_mut()
        .filter(|turn| turn.person_input && turn.seq.is_some())?;
    let input = state.unsent.pop_front_if(|input| input.seq == turn.seq)?;
    turn.held = Some(input.say);
    state.releasing = false;
    state.release_queued = false;
    Some(turn.id.clone())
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
