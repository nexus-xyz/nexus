//! Answers this window did not ask for: the web app, a phone or another window did. The core protocol tells of them, and
//! the open chat shows them as it shows its own. A Gateway without the protocol tells of none, so nothing here runs.
use super::over_core::InLog;
use super::*;
use crate::gateway::chat_turn::{ChatTurn, Doing, End};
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

/// A turn from elsewhere.
pub(super) struct News {
    turn: String,
    question: String,
}

impl Owner {
    /// Follows chat `open`, and any other chat only while an answer in it is followed.
    pub(super) fn follow(&mut self, open: Option<&str>, client: Option<Client>, cx: &mut Context<Self>) {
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
                } else if let Some(waiting) = store.queue().into_iter().flatten().find(|one| one.turn == id)
                    && waiting.held
                {
                    state.take_back_held(&mut run, waiting.error.is_some());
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

    /// The turn from elsewhere that runs in chat `id`, once.
    pub(super) fn take_news(&mut self, id: &str) -> Option<News> {
        self.followed.get_mut(id)?.news.take()
    }

    /// The question and its answer so far join chat `id`, as a run that the protocol feeds.
    pub(super) fn show(&mut self, id: &str, key: u64, mut run: Run, news: News, cx: &mut Context<Self>) {
        run.accepted = true;
        run.log = Some(InLog {
            turn: Some(news.turn),
            mine: false,
            doing: None,
        });
        // A chat read while its answer runs ends with the question.
        let asked = run
            .entries
            .last()
            .filter(|entry| entry.role == crate::model::Role::User);
        let asked = asked.is_some_and(|entry| entry.text.trim() == news.question.trim());
        let mut state = self.state.borrow_mut();
        let last = run.entries.iter().map(|entry| entry.id).max().unwrap_or(0);
        state.next_entry = state.next_entry.max(last);
        if !asked {
            let question = Message::user(state.entry(), news.question, Draft::default());
            run.entries.push(question);
        }
        run.entries.push(Message::answer(state.entry()));
        state.runs.insert(key, run);
        drop(state);
        if let Some(followed) = self.followed.get_mut(id) {
            let turns = followed.feed.read(cx).store().turns();
            followed.known = turns.last().map(|span| span.first).max(followed.known);
        }
        self.look(id, cx);
        cx.notify();
    }

    /// Whether chat `id` has messages the window never saw, once.
    pub(super) fn take_missed(&mut self, id: &str) -> bool {
        let followed = self.followed.get_mut(id);
        followed.is_some_and(|followed| std::mem::take(&mut followed.missed))
    }

    /// The run that followed an answer has not the messages Gateway stored: the chat takes Gateway's.
    pub(super) fn missed(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(followed) = self.followed.get_mut(id) {
            followed.missed = true;
            cx.notify();
        }
    }
}

/// Stops an answer that runs elsewhere. Its end comes from the server, as the end of every followed answer does. The
/// error says why the server did not take it.
pub(super) fn stop(client: &Client, session: String) -> impl Future<Output = Result<(), String>> + use<> {
    let args = SessionCommandArgs {
        session,
        idempotency_key: Client::new_key(),
    };
    let answer = change::<InterruptSession>(client, args);
    async move { answer.await.map(drop).map_err(|error| words::refused(&error)) }
}

impl State {
    /// Brings `run`'s answer up to what the protocol tells of its turn. Returns whether something changed.
    fn told(&mut self, run: &mut Run, turn: ChatTurn) -> bool {
        let Some(entry) = run.entries.last_mut() else {
            return false;
        };
        let grew = entry.streamed != turn.answer;
        let shown = run
            .log
            .as_mut()
            .map(|log| std::mem::replace(&mut log.doing, turn.doing));
        let began = turn.doing.is_some() && shown.flatten() != turn.doing;
        if !grew && !began && turn.end.is_none() {
            return false;
        }
        // Text that comes after the search began says that it ended.
        entry.searching_web = began && matches!(turn.doing, Some((_, Doing::SearchingWeb)));
        entry.writing_page |= matches!(turn.doing, Some((_, Doing::WritingPage)));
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
