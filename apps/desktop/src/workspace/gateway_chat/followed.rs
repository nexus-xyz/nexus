//! Answers this window did not ask for: the web app, a phone or another window did. The core protocol tells of them, and
//! the open chat shows them as it shows its own. A Gateway without the protocol tells of none, so nothing here runs.
use super::super::View;
use super::over_core::InLog;
use super::*;
use crate::gateway::chat_turn::{ChatTurn, End};
use nexus_desktop_protocol::{SessionFeed, change, words};
use nexus_protocol::args::SessionCommandArgs;
use nexus_protocol::ops::InterruptSession;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::Client;
use nexus_session_store::Phase;

/// The most questions of this window kept to tell its own turns apart. A Gateway without the protocol never asks for them.
const ASKED: usize = 32;

/// A question this window sent over the REST API. The protocol tells of its turn too, and that turn is not news.
pub(super) struct Asked {
    turn: u64,
    /// None: the chat is new, and Gateway has not named it.
    session: Option<String>,
    text: String,
}

#[derive(Default)]
pub(super) struct AskedHere(std::collections::VecDeque<Asked>);

impl AskedHere {
    pub(super) fn push(&mut self, turn: u64, session: Option<String>, text: &str) {
        if self.0.len() == ASKED {
            self.0.pop_front();
        }
        let text = text.trim().to_owned();
        self.0.push_back(Asked { turn, session, text });
    }
    pub(super) fn named(&mut self, turn: u64, id: &str) {
        if let Some(asked) = self.0.iter_mut().find(|asked| asked.turn == turn) {
            asked.session = Some(id.to_owned());
        }
    }
    /// Gateway never took it, so it has no turn.
    pub(super) fn refused(&mut self, turn: u64) {
        self.0.retain(|asked| asked.turn != turn);
    }
    /// Whether the turn with `question` is one of this window's. Each of its questions has one turn. Gateway can write
    /// more after the words, such as a line for each file.
    fn take(&mut self, session: &str, question: &str) -> bool {
        let mine =
            |asked: &Asked| asked.session.as_deref() == Some(session) && question.trim().starts_with(&asked.text);
        let at = self.0.iter().position(mine);
        at.is_some_and(|at| self.0.remove(at).is_some())
    }
    fn forget(&mut self, session: &str) {
        self.0.retain(|asked| asked.session.as_deref() != Some(session));
    }
}

/// A chat the protocol tells of.
pub(super) struct Followed {
    feed: Entity<SessionFeed>,
    client: Client,
    /// The start of the last turn the window knows. None: the server has not caught up yet.
    known: Option<Seq>,
    /// A turn from elsewhere that runs, for the window to show.
    news: Option<News>,
    /// The chat has messages the window never saw: read it again.
    missed: bool,
    _changes: Subscription,
}

#[derive(Clone)]
struct News {
    turn: String,
    question: String,
}

impl Owner {
    /// Follows chat `open`, and any other chat only while an answer in it is followed.
    fn follow(&mut self, open: Option<&str>, client: Option<Client>, cx: &mut Context<Self>) {
        let state = self.state.borrow();
        self.followed.retain(|session, _| {
            let answering = |run: &Run| run.running && run.log.is_some() && run.id.as_ref() == Some(session);
            open == Some(session) || state.runs.values().any(answering)
        });
        drop(state);
        let followed = &self.followed;
        self.state
            .borrow_mut()
            .routes
            .retain(|session, _| followed.contains_key(session));
        let (Some(open), Some(client)) = (open, client) else {
            return;
        };
        if self.followed.contains_key(open) {
            return;
        }
        let feed = cx.new(|cx| SessionFeed::new(client.clone(), open, cx));
        let session = open.to_owned();
        let changes = cx.observe(&feed, move |owner, _, cx| owner.look(&session, cx));
        let followed = Followed {
            feed,
            client,
            known: None,
            news: None,
            missed: false,
            _changes: changes,
        };
        self.followed.insert(open.to_owned(), followed);
    }

    /// Takes what the protocol told of `session` into its run, and finds turns that began elsewhere.
    pub(super) fn look(&mut self, session: &str, cx: &mut Context<Self>) {
        let Some(followed) = self.followed.get_mut(session) else {
            return;
        };
        let store = followed.feed.read(cx).store();
        let mut state = self.state.borrow_mut();
        if !state.current() || *store.phase() != Phase::Live {
            return;
        }
        // A server that does not list what waits cannot say that it holds a question.
        match store.queue() {
            Some(_) => state.routes.insert(session.to_owned(), followed.client.clone()),
            None => state.routes.remove(session),
        };
        let mut told = false;
        // The turn that feeds this window's run.
        let mut fed = None;
        let answering = |run: &Run| run.running && run.id.as_deref() == Some(session);
        let running = state.runs.iter().find(|(_, run)| answering(run)).map(|(key, _)| *key);
        if let Some(key) = running
            && let Some(mut run) = state.runs.remove(&key)
        {
            if let Some(id) = run.log.as_ref().and_then(|log| log.turn.clone()) {
                if let Some(turn) = ChatTurn::read(store, &id) {
                    told |= !std::mem::replace(&mut run.accepted, true);
                    run.sent = None;
                    run.edit = None;
                    told |= state.told(&mut run, turn);
                } else if run.accepted {
                    // The server's log starts anew without this turn.
                    state.settle(&mut run, Outcome::Stopped);
                    followed.missed = true;
                    told = true;
                } else if store
                    .queue()
                    .into_iter()
                    .flatten()
                    .any(|one| one.turn == id && one.held)
                {
                    state.take_back_held(&mut run);
                }
                fed = Some(id);
            }
            state.runs.insert(key, run);
        }
        let busy = state.runs.values().any(answering);
        let ended = |span: &&nexus_session_store::TurnSpan| span.last.is_some();
        // The log starts anew, such as after a rewind.
        followed.known.take_if(|known| store.after() < *known);
        let known = *followed.known.get_or_insert_with(|| {
            if !busy {
                state.asked.forget(session);
            }
            store.turns().iter().rev().find(ended).map_or(Seq(0), |span| span.first)
        });
        for span in store.turns().iter().filter(|span| span.first > known) {
            if fed.as_ref() == Some(&span.id) {
                followed.known = Some(span.first);
                continue;
            }
            let question = ChatTurn::read(store, &span.id)
                .map(|turn| turn.question)
                .unwrap_or_default();
            if !state.asked.take(session, &question) {
                if span.last.is_none() {
                    // It waits while this window's own answer runs: that one ends first.
                    if !busy {
                        told |= followed.news.as_ref().is_none_or(|news| news.turn != span.id);
                        followed.news = Some(News {
                            turn: span.id.clone(),
                            question,
                        });
                    }
                    break;
                }
                followed.missed = true;
                told = true;
            }
            followed.known = Some(span.first);
        }
        if followed.news.as_ref().is_some_and(|news| {
            let running = |span: &&nexus_session_store::TurnSpan| span.id == news.turn && span.last.is_none();
            !store.turns().iter().any(|span| running(&span))
        }) {
            followed.news = None;
        }
        drop(state);
        self.send_all(cx);
        if told {
            cx.notify();
        }
    }
}

impl State {
    /// Brings `run`'s answer up to what the protocol tells of its turn. Returns whether something changed.
    fn told(&mut self, run: &mut Run, turn: ChatTurn) -> bool {
        let Some(entry) = run.entries.last_mut() else {
            return false;
        };
        let grew = entry.streamed != turn.answer;
        if !grew && turn.end.is_none() {
            return false;
        }
        entry.streamed = turn.answer;
        entry.page = turn.page;
        entry.web_sources = turn.sources;
        entry.touch();
        let outcome = match turn.end {
            None => return true,
            Some(End::Answered) => Outcome::Complete,
            Some(End::Stopped) => Outcome::Stopped,
            Some(End::Failed(why)) => {
                entry.error = Some(why.into());
                Outcome::Failed
            }
        };
        self.settle(run, outcome);
        true
    }
}

impl Workspace {
    /// Follows the open chat, and shows what the protocol told of it.
    pub(in crate::workspace) fn follow_gateway_chat(&mut self, cx: &mut Context<Self>) {
        let open = matches!(self.view, View::Chat) && !self.chat_open.loading;
        let id = open.then(|| self.open_chat.head(cx).id().map(String::from)).flatten();
        let core = id.as_ref().and_then(|_| self.account_gateway()?.core());
        if self.chat_run.binding.is_none() && (core.is_none() || !self.ensure_gateway_execution(cx)) {
            return;
        }
        if !self.chat_binding_current(cx) {
            return;
        }
        let binding = self.chat_run.binding.as_ref().expect("current execution").clone();
        let idle = self.chat_turns.asking.is_none();
        let news = binding.owner.update(cx, |owner, cx| {
            owner.follow(id.as_deref(), core, cx);
            let followed = owner.followed.get_mut(id.as_deref()?)?;
            followed.news.take_if(|_| idle)
        });
        if let Some((id, news)) = id.zip(news) {
            self.show_followed(&binding, id, news, cx);
        }
    }

    /// Leaves the open chat: its feed goes, unless an answer in it is followed.
    pub(in crate::workspace) fn unfollow_gateway_chat(&mut self, cx: &mut App) {
        if let Some(binding) = &self.chat_run.binding {
            binding.owner.update(cx, |owner, cx| owner.follow(None, None, cx));
        }
    }

    /// The question and its answer so far join the open chat, as a run that the protocol feeds.
    fn show_followed(&mut self, binding: &Binding, id: String, news: News, cx: &mut Context<Self>) {
        self.chat_open.read.mutated(Some(&id));
        self.chat_open.kept.mutated();
        let turn = binding.state.borrow_mut().turn();
        let key = self.chat_run.at.unwrap_or(turn);
        let mut run = self.capture_gateway_run(key, turn, cx);
        run.accepted = true;
        run.log = Some(InLog {
            turn: Some(news.turn),
            mine: false,
        });
        // A chat read while its answer runs ends with the question.
        let asked = run
            .entries
            .last()
            .filter(|entry| entry.role == crate::model::Role::User);
        let asked = asked.is_some_and(|entry| entry.text.trim() == news.question.trim());
        self.chat_run.at = Some(key);
        binding.owner.update(cx, |owner, cx| {
            let mut state = owner.state.borrow_mut();
            let last = run.entries.iter().map(|entry| entry.id).max().unwrap_or(0);
            state.next_entry = state.next_entry.max(last);
            if !asked {
                let question = Message::user(state.entry(), news.question, Draft::default());
                run.entries.push(question);
            }
            run.entries.push(Message::answer(state.entry()));
            state.runs.insert(key, run);
            drop(state);
            if let Some(followed) = owner.followed.get_mut(&id) {
                let turns = followed.feed.read(cx).store().turns();
                followed.known = turns.last().map(|span| span.first).max(followed.known);
            }
            owner.look(&id, cx);
            cx.notify();
        });
    }

    /// Reads the open chat again when a turn from elsewhere began and ended while this window could not hear of it.
    pub(super) fn read_missed(&mut self, cx: &mut Context<Self>) {
        let Some(binding) = self
            .chat_run
            .binding
            .clone()
            .filter(|_| self.chat_turns.asking.is_none())
        else {
            return;
        };
        let Some(id) = self.open_chat.head(cx).id().map(String::from) else {
            return;
        };
        let missed = binding.owner.update(cx, |owner, _| {
            let followed = owner.followed.get_mut(&id);
            followed.is_some_and(|followed| std::mem::take(&mut followed.missed))
        });
        if !missed {
            return;
        }
        if let Some(key) = self.chat_run.at.take() {
            binding.state.borrow_mut().runs.remove(&key);
        }
        if let Some(read) = self
            .account_gateway()
            .and_then(|account| account.open_session(id.clone()))
        {
            self.chat_open.read.dispatched_again(id, read);
        }
    }

    /// The run that followed an answer has not the messages Gateway stored: the chat takes Gateway's.
    pub(super) fn chat_missed(&self, id: &str, cx: &mut Context<Self>) {
        let Some(binding) = &self.chat_run.binding else {
            return;
        };
        binding.owner.update(cx, |owner, cx| {
            if let Some(followed) = owner.followed.get_mut(id) {
                followed.missed = true;
                cx.notify();
            }
        });
    }

    /// Stops an answer that runs elsewhere. Its end comes from the server, as the end of every followed answer does.
    pub(super) fn stop_followed(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(client) = self.account_gateway().and_then(|account| account.core()) else {
            return;
        };
        let args = SessionCommandArgs {
            session: id,
            idempotency_key: Client::new_key(),
        };
        let answer = change::<InterruptSession>(&client, args);
        cx.spawn(async move |this, cx| {
            if let Err(error) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(words::refused(&error).into());
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
