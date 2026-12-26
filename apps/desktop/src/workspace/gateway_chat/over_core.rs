//! A question that goes over the core protocol, when the open chat's server speaks it. The answer goes on when this
//! window closes, and any app can stop it.
//!
//! Its images and files go first ([`files`]).
//!
//! A question with an @-mention of a bot or with a Library artifact goes over the REST API, as every question does on a
//! Gateway without the protocol. So does one with a team or web search, when the server does not take those with a
//! message. So does one the server would not take, a file of it included: the REST API's refusal says why, and what to
//! do about it.
use super::*;
use crate::gateway::chat_turn::Doing;
use futures::FutureExt as _;
use futures::future::LocalBoxFuture;
use nexus_desktop_protocol::{change, words};
use nexus_protocol::args::{
    ChangeQueuedMessageArgs, ConfigureSessionArgs, QueueChange, SendSessionMessageArgs, SessionCommandArgs,
};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{ChangeQueuedMessage, ConfigureSession, InterruptSession, SendSessionMessage};
use nexus_protocol::wire::Seq;
use nexus_protocol_client::{CallError, Client, Status};

mod files;

/// The turn in the server's log that feeds a run's answer.
#[derive(Clone)]
pub(super) struct InLog {
    /// None: the server has not said yet which turn the question gets.
    pub turn: Option<String>,
    /// This window asked.
    pub mine: bool,
    /// The last tool shown at work.
    pub doing: Option<(Seq, Doing)>,
}

/// Why a question has no turn.
pub(super) enum Untaken {
    /// The server does not have it.
    Refused,
    /// It was behind an answer that was stopped or failed, so it waits for the person.
    Held,
    /// The server did not answer, so nobody knows.
    Unheard(CallError),
}

/// A question on its way. Its owner waits for the answer ([`Owner::send_all`]).
pub(super) struct Sending {
    /// The window's own number of the turn.
    turn: u64,
    client: Client,
    session: String,
    answer: LocalBoxFuture<'static, Result<String, Untaken>>,
}

impl State {
    /// Sends `run`'s question over the protocol. False: it has to go over the REST API.
    pub(super) fn send_over_core(&mut self, run: &mut Run, text: &str, payload: &Draft) -> bool {
        let Some((session, client)) = run.id.as_ref().and_then(|id| self.routes.get_key_value(id)) else {
            return false;
        };
        let choices = &run.choices;
        let team = choices.team.clone().filter(|team| !team.is_empty());
        let settings = client
            .hello()
            .is_some_and(|hello| hello.features.contains(&Feature::ChatSettings));
        let plain = files::go(payload)
            && !text.trim().is_empty()
            && (settings || (team.is_none() && !choices.web_search && !choices.patch_web_search))
            && !(choices.bots && crate::gateway::mentions_bot(text));
        if !plain || client.status() != Status::Up {
            return false;
        }
        // The model is the chat's own, and another app may have changed it. Empty: Nexus picks.
        let model = run.model.as_ref().map(|model| model.id.clone());
        let model = ConfigureSessionArgs {
            session: session.clone(),
            agent: None,
            model: Some(model.filter(|model| model != crate::model::AUTO).unwrap_or_default()),
            effort: None,
            mode: None,
            fast: None,
            idempotency_key: Client::new_key(),
            ..ConfigureSessionArgs::default()
        };
        let mut message = SendSessionMessageArgs {
            session: session.clone(),
            text: text.to_owned(),
            attachments: Vec::new(),
            turn: None,
            team,
            web_search: settings.then_some(choices.web_search),
            delivery: None,
            idempotency_key: Client::new_key(),
        };
        let to = client.clone();
        let payload = payload.clone();
        let answer = async move {
            message.attachments = files::send(&to, &message.session, &payload)
                .await
                .ok_or(Untaken::Refused)?;
            // Nothing is asked before the model is right.
            change::<ConfigureSession>(&to, model)
                .await
                .map_err(|_| Untaken::Refused)?;
            match change::<SendSessionMessage>(&to, message).await {
                Ok(taken) => Ok(taken.turn),
                Err(error @ (CallError::Lost | CallError::TimedOut)) => Err(Untaken::Unheard(error)),
                Err(_) => Err(Untaken::Refused),
            }
        };
        self.sending.push(Sending {
            turn: run.turn,
            client: client.clone(),
            session: session.clone(),
            answer: answer.boxed_local(),
        });
        run.log = Some(InLog {
            turn: None,
            mine: true,
            doing: None,
        });
        true
    }

    /// The server holds `run`'s question. Takes it back: to ask over the REST API when the server could not ask it
    /// (`failed`), else to wait in this window's tray.
    pub(super) fn take_back_held(&mut self, run: &mut Run, failed: bool) {
        let Some((session, client)) = run.id.as_ref().and_then(|id| self.routes.get_key_value(id)) else {
            return;
        };
        let Some(turn) = run.log.as_mut().and_then(|log| log.turn.take()) else {
            return;
        };
        let taken = take_back(client, session, &turn);
        let answer = async move {
            match taken.await {
                Ok(_) if failed => Err(Untaken::Refused),
                Ok(_) => Err(Untaken::Held),
                // It was asked in the meantime.
                Err(_) => Ok(turn),
            }
        };
        self.sending.push(Sending {
            turn: run.turn,
            client: client.clone(),
            session: session.clone(),
            answer: answer.boxed_local(),
        });
    }

    /// Takes back `run`'s question, which Stop ended before the server asked it.
    pub(super) fn withdraw(&self, run: &Run) -> Option<LocalBoxFuture<'static, ()>> {
        let turn = run.log.as_ref().filter(|log| log.mine)?.turn.clone()?;
        let (session, client) = self.routes.get_key_value(run.id.as_ref()?)?;
        Some(withdraw(client.clone(), session.clone(), turn).boxed_local())
    }

    /// What the server said to the question of the window's turn `turn`. None: that turn ended in the meantime.
    fn answered(&mut self, turn: u64, answer: &Result<String, Untaken>) -> Option<()> {
        let key = self.runs.iter().find(|(_, run)| run.running && run.turn == turn)?.0;
        let key = *key;
        let mut run = self.runs.remove(&key)?;
        match answer {
            Ok(turn) => {
                run.log = Some(InLog {
                    turn: Some(turn.clone()),
                    mine: true,
                    doing: None,
                });
            }
            Err(Untaken::Refused) => {
                let (text, payload) = asked(&run);
                self.launch_over_rest(&mut run, text, payload);
            }
            Err(Untaken::Held) => {
                let (text, payload) = asked(&run);
                // One that came from the tray goes back there by itself.
                let typed = run.sent.is_none();
                self.settle(&mut run, Outcome::Stopped);
                if typed {
                    self.queues.update(&run.queue_key, |queue| {
                        let seq = queue.enqueue(text, payload);
                        queue.promote(seq);
                        queue.hold();
                    });
                }
            }
            Err(Untaken::Unheard(error)) => {
                if let Some(entry) = run.entries.last_mut() {
                    entry.error = Some(words::refused(error).into());
                    entry.touch();
                }
                self.settle(&mut run, Outcome::Failed);
            }
        }
        self.runs.insert(key, run);
        Some(())
    }
}

/// The words and the files of the question that `run`'s last answer is for.
fn asked(run: &Run) -> (String, Draft) {
    let asked = run.entries.iter().rev().nth(1);
    asked
        .map(|entry| (entry.text.to_string(), entry.attachments.clone()))
        .unwrap_or_default()
}

/// Takes a message out of the server's queue. The call goes out now, before the answer is asked for.
fn take_back(
    client: &Client,
    session: &str,
    turn: &str,
) -> LocalBoxFuture<'static, Result<<ChangeQueuedMessage as nexus_protocol::ops::Operation>::Answer, CallError>> {
    let args = ChangeQueuedMessageArgs {
        session: session.to_owned(),
        message: turn.to_owned(),
        change: QueueChange::Cancel,
        idempotency_key: Client::new_key(),
    };
    change::<ChangeQueuedMessage>(client, args)
}

/// Takes the question back, or stops its answer when it was asked in the meantime.
async fn withdraw(client: Client, session: String, turn: String) {
    if let Err(CallError::Refused(_)) = take_back(&client, &session, &turn).await {
        let args = SessionCommandArgs {
            session,
            idempotency_key: Client::new_key(),
        };
        let _ = change::<InterruptSession>(&client, args).await;
    }
}

impl Owner {
    /// Waits for the server's word on each question that just went out.
    pub(super) fn send_all(&mut self, cx: &mut Context<Self>) {
        let sending = std::mem::take(&mut self.state.borrow_mut().sending);
        for Sending {
            turn,
            client,
            session,
            answer,
        } in sending
        {
            cx.spawn(async move |owner, cx| {
                let answer = answer.await;
                let known = owner.update(cx, |owner, cx| {
                    let known = owner.state.borrow_mut().answered(turn, &answer).is_some();
                    if known {
                        owner.look(&session, cx);
                        owner.send_all(cx);
                        cx.notify();
                    }
                    known
                });
                // Stopped before the server said which turn it is.
                if let (Ok(false), Ok(asked)) = (known, answer) {
                    withdraw(client, session, asked).await;
                }
            })
            .detach();
        }
    }
}
