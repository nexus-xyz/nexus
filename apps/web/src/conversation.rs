//! One chat, live: its stored events, the answer that streams, and what the person sent.
//!
//! The app keeps the ones opened last, so an answer goes on while the person reads another chat. The transcript is
//! the shared session store's, and text streams through the shared "Show replies" rules
//! (`nexus_view_models::session::SessionView`), as in Desktop.

use std::collections::VecDeque;
use std::time::Duration;

use futures::FutureExt as _;
use futures::future::LocalBoxFuture;
use gpui_kit::prelude::*;
use gpui_kit::{App, BackgroundExecutor, Context, Entity, EventEmitter, SharedString, Subscription, Task};
use nexus_desktop_protocol::SessionFeed;
use nexus_protocol::args::{
    ChangeQueuedMessageArgs, ConfigureSessionArgs, QueueChange, RewindSessionArgs, SendSessionMessageArgs,
    SessionCommandArgs,
};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    ChangeQueuedMessage, ConfigureSession, InterruptSession, Operation, RewindSession, SendSessionMessage,
};
use nexus_protocol::wire::Seq;
use nexus_protocol_client::{CallError, Client};
use nexus_session_store::{Phase, SessionStore};
use nexus_session_types::event::PermissionMode;
use nexus_view_models::session::{Input, SessionView, Status};

use crate::images::{self, Message};
use crate::lines::{Line, Lines};
pub use crate::outbox::Waiting;
use crate::outbox::{Outbox, Sent};
use crate::{notice, samples};

/// How many times a message goes out when the server does not answer. Each has the same key, so it is taken once.
const TRIES: usize = 3;

/// Where the chat's events come from.
enum Source {
    /// A new chat: Nexus has none for it until its first message.
    Unborn,
    Live {
        client: Client,
        feed: Entity<SessionFeed>,
        _changes: Subscription,
    },
    /// The preview's: written here, sent nowhere.
    Sample(Box<SessionStore>),
}

/// What the app hears of a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// This message did not go out, or was taken back: the composer gets it.
    Unsent(Message),
}

/// Whether the chat can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Loading,
    Open,
    /// Nexus has no such chat, or not for this person.
    Missing,
    /// It did not open, and why. [`Conversation::open_again`] tries again.
    Failed(SharedString),
}

pub struct Conversation {
    source: Source,
    view: SessionView,
    lines: Lines,
    outbox: Outbox,
    /// The keys of the messages to post, in order. One whose images go up holds back the ones after it.
    line: VecDeque<String>,
    uploading: bool,
    /// The last message with images, to ask it again: the server gives no image back.
    asked: Option<Message>,
    /// Whether a chat that this page made may search the web: its messages say it.
    web_search: Option<bool>,
    /// Why the last message did not go out.
    trouble: Option<SharedString>,
    /// The session's machine did not answer the last change.
    unreachable: bool,
    /// The last event read: a new one says that the machine answers.
    last: Seq,
    start: web_time::Instant,
    wake: Option<Task<()>>,
}

impl EventEmitter<Told> for Conversation {}

impl Conversation {
    fn from(source: Source, cx: &mut Context<Self>) -> Conversation {
        Conversation {
            source,
            view: SessionView::default(),
            lines: Lines::default(),
            outbox: Outbox::default(),
            line: VecDeque::new(),
            uploading: false,
            asked: None,
            web_search: None,
            trouble: None,
            unreachable: false,
            last: Seq(0),
            start: cx.background_executor().now(),
            wake: None,
        }
    }

    /// A new chat. [`born`](Self::born) makes it live.
    pub fn unborn(cx: &mut Context<Self>) -> Conversation {
        Self::from(Source::Unborn, cx)
    }

    /// Chat `id`, watched until the entity goes.
    pub fn live(client: Client, id: &str, cx: &mut Context<Self>) -> Conversation {
        let source = Self::watch(client, id, cx);
        Self::from(source, cx)
    }

    /// A chat that reaches no server, with what `store` holds.
    pub fn sample(store: SessionStore, cx: &mut Context<Self>) -> Conversation {
        let mut chat = Self::from(Source::Sample(Box::new(store)), cx);
        chat.read(cx);
        chat
    }

    fn watch(client: Client, id: &str, cx: &mut Context<Self>) -> Source {
        let feed = cx.new(|cx| SessionFeed::new(client.clone(), id, cx));
        Source::Live {
            _changes: cx.observe(&feed, |this, _, cx| this.read(cx)),
            client,
            feed,
        }
    }

    /// Nexus made the new chat: what the person sent goes to it.
    pub fn born(&mut self, client: Client, id: &str, web_search: Option<bool>, cx: &mut Context<Self>) {
        self.web_search = web_search;
        self.source = Self::watch(client, id, cx);
        for key in self.outbox.keys() {
            self.post(key, cx);
        }
        cx.notify();
    }

    /// Nexus started a Code session with the first message, which is its turn `turn`. The ones after it go out now.
    pub fn started(&mut self, client: Client, id: &str, turn: String, cx: &mut Context<Self>) {
        self.source = Self::watch(client, id, cx);
        let mut keys = self.outbox.keys().into_iter();
        if let Some(first) = keys.next() {
            self.outbox.accepted(&first, turn, false);
        }
        for key in keys {
            self.post(key, cx);
        }
        cx.notify();
    }

    /// The key and the words of the message that a new session starts with.
    pub fn first_message(&self) -> Option<(String, String)> {
        let key = self.outbox.keys().into_iter().next()?;
        let text = self.outbox.get(&key)?.text.to_string();
        Some((key, text))
    }

    /// Nexus did not make the new chat: what the person sent comes back to the composer.
    pub fn not_born(&mut self, why: String, cx: &mut Context<Self>) {
        self.trouble = Some(why.into());
        for message in self.take_unsent() {
            cx.emit(Told::Unsent(message));
        }
        cx.notify();
    }

    /// Takes out what the server has not taken yet. Its turn comes for the rest, with or without this page.
    pub fn take_unsent(&mut self) -> Vec<Message> {
        let sent = self.outbox.take_all().into_iter();
        sent.filter(|sent| sent.turn.is_none()).map(Sent::message).collect()
    }

    /// The words the server has not taken yet, in order. They stay on their way.
    pub fn sending(&self) -> impl Iterator<Item = String> {
        let words = self.outbox.not_taken().map(|sent| sent.text.to_string());
        words.filter(|text| !text.trim().is_empty())
    }

    /// Its id. None: a new chat that Nexus has not made yet.
    pub fn id<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        self.store(cx).map(SessionStore::session).filter(|id| !id.is_empty())
    }

    /// Whether Nexus still has to make it.
    pub fn is_unborn(&self) -> bool {
        matches!(self.source, Source::Unborn)
    }

    /// A message has not gone out, or waits.
    pub fn has_unsent(&self) -> bool {
        !self.outbox.is_empty()
    }

    pub fn state(&self, cx: &App) -> State {
        let Some(store) = self.store(cx) else {
            return State::Open;
        };
        match store.phase() {
            Phase::Ended(error) if GONE.contains(&error.code.as_str()) => State::Missing,
            Phase::Ended(error) => State::Failed(notice::said(error).into()),
            Phase::CatchingUp if store.events().is_empty() => State::Loading,
            Phase::CatchingUp | Phase::Live => State::Open,
        }
    }

    pub fn open_again(&mut self, cx: &mut Context<Self>) {
        if let Source::Live { feed, .. } = &self.source {
            feed.clone().update(cx, |feed, cx| feed.open_again(cx));
        }
    }

    pub(crate) fn store<'a>(&'a self, cx: &'a App) -> Option<&'a SessionStore> {
        match &self.source {
            Source::Unborn => None,
            Source::Live { feed, .. } => Some(feed.read(cx).store()),
            Source::Sample(store) => Some(store),
        }
    }

    /// The transcript: what is stored, then the messages on their way.
    pub fn lines(&self) -> impl Iterator<Item = Line> {
        let sent = |sent: &Sent| Line::question(sent.text.clone(), images::names(&sent.images));
        self.lines.iter().cloned().chain(self.outbox.on_their_way().map(sent))
    }

    /// The messages the transcript does not show yet.
    pub fn on_their_way(&self) -> impl Iterator<Item = &Sent> {
        self.outbox.on_their_way()
    }

    /// Names the message that the event `seq` tells of, in [`change_waiting`](Self::change_waiting). None: this page
    /// did not send it, or it does not wait any more.
    pub fn key_of(&self, seq: i64) -> Option<&str> {
        self.outbox.logged(seq).map(|sent| sent.key.as_str())
    }

    /// The connection and the session's id, for a change of its own. None: it is not on the server.
    pub fn client(&self, cx: &App) -> Option<(Client, String)> {
        match &self.source {
            Source::Live { client, feed, .. } => Some((client.clone(), feed.read(cx).store().session().to_owned())),
            _ => None,
        }
    }

    /// Whether the session's machine did not answer the last change. Its next answer or event ends that.
    pub fn is_unreachable(&self) -> bool {
        self.unreachable
    }

    /// Notes whether the machine answered a change.
    pub fn heard<T>(&mut self, answer: &Result<T, CallError>) {
        match answer {
            Ok(_) => self.unreachable = false,
            Err(CallError::Refused(error)) if notice::is_unreachable(error) => self.unreachable = true,
            Err(_) => {}
        }
    }

    /// The mode the session goes on in.
    pub fn set_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        let Some((client, session)) = self.client(cx) else {
            return;
        };
        let args = ConfigureSessionArgs {
            session,
            agent: None,
            model: None,
            effort: None,
            mode: Some(mode.as_str().to_owned()),
            fast: None,
            idempotency_key: Client::new_key(),
            ..ConfigureSessionArgs::default()
        };
        let answer = change::<ConfigureSession>(&client, args);
        self.say_refused(answer, cx);
    }

    /// Why the last change did not go through.
    pub fn refusal(&self) -> Option<SharedString> {
        self.trouble.clone()
    }

    /// The answer as it streams, as much as shows now. None: nothing is being answered.
    pub fn streaming(&self, cx: &App) -> Option<SharedString> {
        let shown = self.view.streaming(self.now(cx.background_executor()));
        let mut text = String::new();
        // A sub-agent's text belongs to its tool call.
        for draft in shown.drafts.iter().filter(|draft| draft.parent.is_none()) {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(draft.text);
        }
        (!text.is_empty() || self.is_busy(cx)).then(|| text.into())
    }

    /// Whether Nexus works on an answer, or is about to.
    pub fn is_busy(&self, cx: &App) -> bool {
        self.store(cx).is_some_and(|store| store.current_turn().is_some())
            || self.outbox.on_their_way().next().is_some()
    }

    /// What to say at the transcript's foot: why the last message did not go out, or why the last answer failed.
    pub fn trouble(&self, cx: &App) -> Option<SharedString> {
        if self.trouble.is_some() || self.is_busy(cx) {
            return self.trouble.clone();
        }
        match Status::of(&Input::from(self.store(cx)?)) {
            Status::Failed(why) => Some(notice::failed_answer(why).into()),
            _ => None,
        }
    }

    /// The question whose answer failed, to ask it again. None also when it had images that this page did not send.
    pub fn failed_question(&self, cx: &App) -> Option<Message> {
        let failed = matches!(Status::of(&Input::from(self.store(cx)?)), Status::Failed(_));
        if !failed || self.is_busy(cx) {
            return None;
        }
        let line = self.lines.last_question()?;
        if line.files.is_none() {
            return Some(line.text.to_string().into());
        }
        let asked = |asked: &&Message| line.files == images::names(&asked.images) && asked.text == line.text.trim();
        self.asked.as_ref().filter(asked).cloned()
    }

    /// Sends `message`. It shows at once, and waits for the connection when there is none.
    pub fn send(&mut self, message: Message, cx: &mut Context<Self>) {
        self.trouble = None;
        let key = Client::new_key();
        let waits = self.is_busy(cx);
        if !message.images.is_empty() {
            self.asked = Some(message.clone());
        }
        self.outbox.push(key.clone(), message, waits);
        match &self.source {
            // `born` sends it.
            Source::Unborn => {}
            Source::Live { .. } => self.post(key, cx),
            Source::Sample(_) => self.answer_here(key, cx),
        }
        cx.notify();
    }

    /// Posts a message once the ones before it went out.
    fn post(&mut self, key: String, cx: &mut Context<Self>) {
        self.line.push_back(key);
        self.post_next(cx);
    }

    fn post_next(&mut self, cx: &mut Context<Self>) {
        while !self.uploading
            && let Some(key) = self.line.pop_front()
        {
            let images = self
                .outbox
                .get(&key)
                .map(|sent| sent.images.clone())
                .unwrap_or_default();
            if images.is_empty() {
                self.post_with(key, Vec::new(), cx);
            } else if let Some((client, session)) = self.client(cx) {
                self.uploading = true;
                let upload = images::upload(client, session, images);
                cx.spawn(async move |this, cx| {
                    let uploaded = upload.await;
                    this.update(cx, |this, cx| {
                        this.uploading = false;
                        match uploaded {
                            Ok(attachments) => this.post_with(key, attachments, cx),
                            Err(error) => this.not_sent(&key, &error, cx),
                        }
                        this.post_next(cx);
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    fn not_sent(&mut self, key: &str, error: &CallError, cx: &mut Context<Self>) {
        self.trouble = Some(notice::refused(error).into());
        if let Some(sent) = self.outbox.take(key) {
            cx.emit(Told::Unsent(sent.message()));
        }
        cx.notify();
    }

    fn post_with(&mut self, key: String, attachments: Vec<String>, cx: &mut Context<Self>) {
        self.outbox.uploaded(&key);
        let Source::Live { client, feed, .. } = &self.source else {
            return;
        };
        let Some(sent) = self.outbox.get(&key) else { return };
        // An older server refuses a field that it does not know.
        let settings = client
            .hello()
            .is_some_and(|hello| hello.features.contains(&Feature::ChatSettings));
        let args = SendSessionMessageArgs {
            session: feed.read(cx).store().session().to_owned(),
            text: sent.text.to_string(),
            attachments,
            turn: None,
            team: None,
            web_search: self.web_search.filter(|_| settings),
            delivery: None,
            idempotency_key: key.clone(),
        };
        let answer = change::<SendSessionMessage>(client, args);
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                this.heard(&answer);
                match answer {
                    Ok(answer) => {
                        this.outbox.accepted(&key, answer.turn, answer.queued);
                        this.read(cx);
                    }
                    Err(error) => this.not_sent(&key, &error, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Whether there is an answer to stop: only Nexus's own can be.
    pub fn is_stoppable(&self, cx: &App) -> bool {
        matches!(self.source, Source::Live { .. }) && self.is_busy(cx)
    }

    /// Stops the answer. What it said stays, and the messages that wait go on.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Source::Live { client, feed, .. } = &self.source else {
            return;
        };
        let args = SessionCommandArgs {
            session: feed.read(cx).store().session().to_owned(),
            idempotency_key: Client::new_key(),
        };
        let answer = change::<InterruptSession>(client, args);
        self.say_refused(answer, cx);
    }

    /// Goes back to before the person's message at event `to`, which comes back to the composer. What came after stays
    /// in the transcript, and files stay as they are. The answer is why it did not.
    pub fn rewind(&self, to: Seq, message: Message, cx: &mut Context<Self>) -> Task<Result<(), SharedString>> {
        let Some((client, session)) = self.client(cx) else {
            return Task::ready(Ok(()));
        };
        let args = RewindSessionArgs {
            session,
            to,
            idempotency_key: Client::new_key(),
        };
        let answer = change::<RewindSession>(&client, args);
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                this.heard(&answer);
                cx.notify();
                answer.map_err(|error| notice::refused(&error))?;
                cx.emit(Told::Unsent(message));
                Ok(())
            })
            // Nobody has the chat open any more.
            .unwrap_or(Ok(()))
        })
    }

    /// The messages that wait for the answer that runs, in order. A server that says no words of them leaves the ones
    /// this page sent.
    pub fn waiting(&self) -> Vec<Waiting> {
        self.outbox.waiting()
    }

    /// Whether [`waiting`](Self::waiting) is the server's own list, with every app's messages.
    pub fn is_waiting_listed(&self) -> bool {
        self.outbox.is_listed()
    }

    /// Sends a message that waits now, or takes it back.
    pub fn change_waiting(&mut self, key: &str, what: QueueChange, cx: &mut Context<Self>) {
        let Source::Live { client, feed, .. } = &self.source else {
            return;
        };
        let Some(message) = self.outbox.turn(key) else {
            return;
        };
        let back = what == QueueChange::Cancel;
        let args = ChangeQueuedMessageArgs {
            session: feed.read(cx).store().session().to_owned(),
            message: message.clone(),
            change: what,
            idempotency_key: Client::new_key(),
        };
        let answer = change::<ChangeQueuedMessage>(client, args);
        if back {
            // Its turn may have started a moment before: then its event brings it back.
            self.outbox.take_back(&message, true);
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                this.heard(&answer);
                let Err(error) = answer else { return };
                if back {
                    this.outbox.take_back(&message, false);
                }
                this.refused(&error, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The first message that no person holds goes now, and the others follow it.
    pub fn resume_waiting(&mut self, cx: &mut Context<Self>) {
        let waiting = self.waiting();
        let resumes = waiting.iter().map(|message| message.resumes);
        if let Some(at) = nexus_view_models::waiting::resume(resumes, self.is_stoppable(cx), false) {
            self.change_waiting(&waiting[at].key, QueueChange::SendNow, cx);
        }
    }

    /// Why a change was refused. One that came too late is no trouble: what it was about is over.
    fn refused(&mut self, error: &CallError, cx: &mut Context<Self>) {
        if !matches!(error, CallError::Refused(error) if error.code == "invalid_request") {
            self.trouble = Some(notice::refused(error).into());
        }
        cx.notify();
    }

    /// Shows why a change was refused.
    fn say_refused<T: 'static>(&self, answer: LocalBoxFuture<'static, Result<T, CallError>>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                this.heard(&answer);
                if let Err(error) = answer {
                    this.refused(&error, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The store changed: reads what is new in it.
    fn read(&mut self, cx: &mut Context<Self>) {
        let now = self.now(cx.background_executor());
        let replies = crate::settings::replies(cx);
        let store = match &self.source {
            Source::Unborn => return,
            Source::Live { feed, .. } => feed.read(cx).store(),
            Source::Sample(store) => store,
        };
        self.view.update(&Input::from(store), replies, now);
        self.lines.read(store.events());
        self.outbox.settle(store.events());
        self.outbox.queued(store.queue());
        if self.last < store.after() {
            self.last = store.after();
            self.unreachable = false;
        }
        self.wait_for_more(cx);
        cx.notify();
    }

    /// Draws again when the reveal lets more text show with no news from the server.
    fn wait_for_more(&mut self, cx: &mut Context<Self>) {
        let now = self.now(cx.background_executor());
        let wake_at = self.view.streaming(now).wake_at;
        self.wake = wake_at.map(|at| {
            let timer = cx
                .background_executor()
                .timer(Duration::from_millis(at.saturating_sub(now)));
            cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, cx| {
                    this.wait_for_more(cx);
                    cx.notify();
                })
                .ok();
            })
        });
    }

    fn now(&self, executor: &BackgroundExecutor) -> u64 {
        let passed = executor.now().saturating_duration_since(self.start);
        u64::try_from(passed.as_millis()).unwrap_or(u64::MAX)
    }

    /// The preview's answer, a word at a time, as a server sends one.
    fn answer_here(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(sent) = self.outbox.take(&key) else { return };
        cx.spawn(async move |this, cx| {
            for step in samples::answer(&sent.text) {
                if let samples::Step::Text(..) = step {
                    cx.background_executor().timer(samples::GAP).await;
                }
                if this.update(cx, |this, cx| this.show(step, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// The next push of a sample chat.
    pub(crate) fn show(&mut self, step: samples::Step, cx: &mut Context<Self>) {
        if let Source::Sample(store) = &mut self.source {
            let push = step.push(store);
            store.apply(push);
        }
        self.read(cx);
    }
}

/// Makes a change, again when its answer is lost: the key makes it count once. The first call takes its place in the
/// order now, before this returns.
pub(crate) fn change<O: Operation + 'static>(
    client: &Client,
    args: O::Args,
) -> LocalBoxFuture<'static, Result<O::Answer, CallError>>
where
    O::Args: 'static,
    O::Answer: 'static,
{
    let client = client.clone();
    let mut answer = Box::pin(client.call::<O>(&args));
    async move {
        let mut tries = 1;
        loop {
            match answer.await {
                Err(CallError::Lost | CallError::TimedOut) if tries < TRIES => {
                    tries += 1;
                    answer = Box::pin(client.call::<O>(&args));
                }
                answer => return answer,
            }
        }
    }
    .boxed_local()
}

/// The codes of a chat that is not there for this person.
const GONE: [&str; 3] = ["session_not_found", "session_deleted", "access_revoked"];
