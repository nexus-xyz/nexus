//! The messages of a cloud session that wait on Gateway, over the core protocol: shown with the ones that wait on the
//! machine, and changed where they wait.
//!
//! A message that goes over the protocol while a turn runs waits on Gateway, so it is not in the machine's log. The
//! server lists what waits (`sessionLive`, `sessionQueue`). The windows know a waiting message by the number of its
//! event, so each of these gets a number of its own here, below zero: an event's number starts at 1.
//!
//! The machine starts what waits there first, and Gateway sends the next one once the machine is free. So Gateway's
//! come last in the list, and none of them moves before one of the machine's.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::future::{BoxFuture, join_all};
use nexus_protocol::args::{ChangeQueuedMessageArgs, QueueChange};
use nexus_protocol::ops::ChangeQueuedMessage;
use nexus_protocol::session::{HeldBy, QueuedMessage};
use nexus_protocol_client::Client;
use serde_json::Value;

use super::core_calls::{Did, change};
use super::own_holds::OwnHolds;
use super::{Machines, Server};
use crate::code::{Block, Transcript};

const AWAY: &str = "Nexus is reconnecting. Try again in a moment.";
const UNHEARD: &str = "Nexus didn't answer. Look at the queue before you try again.";
const LEFT: &str = "This message does not wait in the queue any more.";
const WORDS_ONLY: &str = "A message that waits can only change its words. Send the files in a new message.";

/// Whether `seq` is a message that waits on Gateway.
pub(crate) fn waits_on_gateway(seq: i64) -> bool {
    seq < 0
}

struct Waiting {
    turn: String,
    seq: i64,
    text: String,
    /// It waits for the person, not for the turn that runs.
    held: bool,
}

/// What waits on Gateway in one session.
#[derive(Default)]
pub(super) struct CoreQueue {
    /// The server says what waits. An older one does not.
    told: bool,
    waiting: Vec<Waiting>,
    /// How many numbers were given: none is given twice.
    numbers: i64,
    /// The messages that a rewrite here holds back.
    holds: HashSet<String>,
    /// The holds that ended here. The server's list may still have them for a moment.
    ended: HashSet<String>,
}

/// What the server's list means for the holds that this app has on record.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Left {
    /// Holds of a rewrite that is over, such as when the app closed in the middle of it. Nobody else ends them.
    pub(super) release: Vec<String>,
    /// The app holds these no longer.
    pub(super) over: Vec<String>,
}

impl CoreQueue {
    /// Takes the server's whole list. A message keeps its number. `own`: the messages that this app held, on record.
    ///
    /// A message goes only when the app held it and the server says that a person holds it. Whatever the server keeps
    /// itself, such as after a Stop, waits for the person. So does a hold of a server that does not say whose it is.
    pub(super) fn take(&mut self, queue: Option<Vec<QueuedMessage>>, own: &BTreeSet<String>) -> Left {
        let Some(queue) = queue else {
            self.forget();
            return Left::default();
        };
        self.told = true;
        let mut left = Left::default();
        for turn in own.iter().filter(|turn| !self.holds.contains(*turn)) {
            let held = queue.iter().find(|one| one.turn == **turn && one.held);
            match held.map(|one| &one.held_by) {
                None | Some(Some(HeldBy::Engine)) => left.over.push(turn.clone()),
                Some(Some(HeldBy::Person)) if self.ended.insert(turn.clone()) => left.release.push(turn.clone()),
                Some(_) => {}
            }
        }
        let still = |turn: &String| {
            let mut held = queue
                .iter()
                .filter(|one| one.held && one.held_by != Some(HeldBy::Engine));
            held.any(|one| one.turn == *turn)
        };
        self.ended.retain(still);
        let known = std::mem::take(&mut self.waiting);
        for one in queue {
            let seq = known.iter().find(|held| held.turn == one.turn).map(|held| held.seq);
            let seq = seq.unwrap_or_else(|| {
                self.numbers += 1;
                -self.numbers
            });
            self.waiting.push(Waiting {
                turn: one.turn,
                seq,
                text: one.text,
                held: one.held,
            });
        }
        left
    }

    /// Nothing tells of the queue any more.
    pub(super) fn forget(&mut self) {
        self.told = false;
        self.waiting.clear();
    }

    /// The server says what waits, so a message that waits there shows here.
    pub(super) fn is_told(&self) -> bool {
        self.told
    }

    /// Each message that waits, and whether it waits for the person.
    pub(super) fn shown(&self) -> Vec<(i64, String, bool)> {
        let shown = |one: &Waiting| (one.seq, one.text.clone(), one.held);
        self.waiting.iter().map(shown).collect()
    }

    fn at(&self, seq: i64) -> Option<usize> {
        self.waiting.iter().position(|one| one.seq == seq)
    }

    /// The turns of message `seq` and of those behind it, now held back: none may pass it while it is rewritten. A
    /// message that is held already waits anyway. To hold it too would end that hold with the rewrite.
    fn hold(&mut self, seq: i64) -> Vec<String> {
        let from = self.at(seq).unwrap_or(self.waiting.len());
        let free = |one: &&Waiting| !one.held || self.ended.contains(&one.turn);
        let held: Vec<String> = self.waiting[from..]
            .iter()
            .filter(free)
            .map(|one| one.turn.clone())
            .collect();
        self.ended.retain(|turn| !held.contains(turn));
        self.holds.extend(held.iter().cloned());
        held
    }

    /// The turns that were held back, in the order they wait.
    fn let_go(&mut self) -> Vec<String> {
        let holds = std::mem::take(&mut self.holds);
        let waiting = self.waiting.iter().map(|one| one.turn.clone());
        let free: Vec<String> = waiting.filter(|turn| holds.contains(turn)).collect();
        self.ended.extend(free.iter().cloned());
        free
    }

    /// The place, from 1, that puts message `seq` just before `before`, or last. None: one of them does not wait any more.
    fn place(&self, seq: i64, before: Option<i64>) -> Option<u32> {
        self.at(seq)?;
        let mut others = self.waiting.iter().filter(|one| one.seq != seq);
        let ahead = match before {
            // One of the machine's: all of those go first.
            Some(before) if !waits_on_gateway(before) => 0,
            Some(before) => others.position(|one| one.seq == before)?,
            None => others.count(),
        };
        u32::try_from(ahead + 1).ok()
    }
}

/// Adds what waits on Gateway to a session's transcript, behind what waits on its machine.
pub(super) fn show(transcript: &mut Transcript, waiting: Vec<(i64, String, bool)>) {
    for (seq, text, held) in waiting {
        if held {
            transcript.queue.hold(seq);
        }
        transcript.blocks.push(Block::Queued { seq, text });
        transcript.starts.push(seq);
    }
}

/// `args` of `call` as the machine takes them. It does not know Gateway's messages: before one of those is last there.
pub(super) fn for_machine(call: &str, mut args: Value) -> Value {
    if call == "wb_queue_move" && args["before"].as_i64().is_some_and(waits_on_gateway) {
        args["before"] = Value::Null;
    }
    args
}

pub(super) async fn change_queued(client: Client, session: String, message: String, change_: QueueChange) -> Did {
    let args = ChangeQueuedMessageArgs {
        session,
        message,
        change: change_,
        idempotency_key: Client::new_key(),
    };
    change::<ChangeQueuedMessage>(client, args).await
}

/// Lets the messages `turns` go, the first one first. What the server did not hear stays on record.
pub(super) async fn release(client: Client, session: String, turns: Vec<String>, own: Arc<OwnHolds>) {
    let free = |turn: &String| {
        change_queued(
            client.clone(),
            session.clone(),
            turn.clone(),
            QueueChange::Hold { held: false },
        )
    };
    let answers = join_all(turns.iter().map(free)).await;
    let heard = |did: &Did| matches!(did, Ok(Ok(()) | Err(Some(_))));
    let answers = turns.into_iter().zip(answers);
    let over: Vec<String> = answers.filter(|(_, did)| heard(did)).map(|(turn, _)| turn).collect();
    own.remove(&session, &over);
}

fn answered(did: Did) -> Result<(), String> {
    match did {
        Ok(Ok(())) => Ok(()),
        Ok(Err(refused)) => Err(refused.unwrap_or_else(|| AWAY.into())),
        Err(_) => Err(UNHEARD.into()),
    }
}

impl Machines {
    fn with_queue<T>(&self, machine: &str, thread: &str, read: impl FnOnce(&mut CoreQueue) -> T) -> Option<T> {
        self.with_server(machine, |server: &mut Server| {
            server
                .followed
                .get_mut(thread)
                .map(|followed| read(&mut followed.queue))
        })
        .flatten()
    }

    /// The older call `call` on a message that waits on Gateway. None: it is about another thing, so it goes elsewhere.
    pub(super) fn queue_over_core(
        &self,
        machine: &str,
        call: &str,
        args: &Value,
    ) -> Option<BoxFuture<'static, Result<(), String>>> {
        let seq = args["seq"].as_i64().filter(|seq| waits_on_gateway(*seq))?;
        let known = ["cancel", "edit", "move", "hold", "steer"];
        let act = call.strip_prefix("wb_queue_").filter(|act| known.contains(act))?;
        let refuse = |why: &str| Some(futures::future::ready(Err(why.to_owned())).boxed());
        let thread = args["threadId"].as_str()?;
        let has = |name: &str| args[name].as_array().is_some_and(|list| !list.is_empty());
        if act == "edit" && (has("images") || has("files")) {
            return refuse(WORDS_ONLY);
        }
        let turn = |queue: &mut CoreQueue| queue.at(seq).map(|at| queue.waiting[at].turn.clone());
        let Some(turn) = self.with_queue(machine, thread, turn).flatten() else {
            return refuse(LEFT);
        };
        let Some((client, session)) = self.over_core(machine, thread) else {
            return refuse(AWAY);
        };
        let one = {
            let (client, session) = (client.clone(), session.clone());
            move |turn: String, change| change_queued(client.clone(), session.clone(), turn, change)
        };
        let own = self.own_holds.clone();
        Some(match act {
            "hold" if args["on"] == true => {
                let turns = self.with_queue(machine, thread, |queue| queue.hold(seq))?;
                async move {
                    // Before they go out: the app can close at any moment after that.
                    own.add(&session, &turns);
                    // All go out at once, so that letting them go cannot come between.
                    let holds = turns
                        .into_iter()
                        .map(|turn| one(turn, QueueChange::Hold { held: true }));
                    join_all(holds).await.into_iter().next().map_or(Ok(()), answered)
                }
                .boxed()
            }
            "hold" => {
                let turns = self.with_queue(machine, thread, CoreQueue::let_go)?;
                release(client, session, turns, own).map(Ok).boxed()
            }
            "edit" => {
                let text = args["text"].as_str()?.to_owned();
                let turns = self.with_queue(machine, thread, CoreQueue::let_go)?;
                async move {
                    let edited = one(
                        turn,
                        QueueChange::Edit {
                            text,
                            attachments: Vec::new(),
                        },
                    )
                    .await;
                    // The rewrite is over, whatever came of it.
                    release(client, session, turns, own).await;
                    answered(edited)
                }
                .boxed()
            }
            "move" => {
                let before = args["before"].as_i64();
                let place = |queue: &mut CoreQueue| queue.place(seq, before);
                let Some(position) = self.with_queue(machine, thread, place).flatten() else {
                    return refuse(LEFT);
                };
                one(turn, QueueChange::Move { position }).map(answered).boxed()
            }
            "steer" => one(turn, QueueChange::SendNow).map(answered).boxed(),
            _ => one(turn, QueueChange::Cancel).map(answered).boxed(),
        })
    }
}

#[cfg(test)]
#[path = "core_queue_tests.rs"]
mod tests;
