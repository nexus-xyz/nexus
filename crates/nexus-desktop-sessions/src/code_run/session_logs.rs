//! The open sessions of this computer, over the core protocol.
//!
//! A session opens from the store, as before. From its last event on, the engine tells each new event and the text as
//! it streams: this app's own workbench with no socket ([`nexus_host::in_app`]), or the background service on its
//! socket. Once the engine said that a session is live, its transcript comes from here and the older pushes of its
//! text are not used.
//!
//! The store stays the source whenever that does not hold: for the first read and for older pages, before the engine
//! is reached or while it is away, for a service that is too old for the protocol, and for an event the protocol left
//! out. So nothing here can keep a session from opening.
//!
//! What the person does goes the same way (`local_commands.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use futures::{Stream, StreamExt as _};
use nexus_host::in_app::{InApp, Said};
use nexus_protocol::session::{EventBody, QueuedMessage, SessionEvents, SessionPush};
use nexus_protocol::wire::{Seq, Time};
use nexus_protocol_client::transport::{Incoming, MemoryServer, Socket, Transport, pair};
use nexus_protocol_client::{BoxFuture, Client, Config, Status, Tokens, TokioRuntime, Watch, WatchItem};
use nexus_remote::local::LocalService;
use nexus_task::SpawnBoxed as _;
use nexus_workbench::Emit;
use nexus_workbench::api::Api;
use nexus_workbench::draft_boundary::{DraftBoundary, DraftTarget};
use nexus_workbench::event::{Delta, DeltaUpdate, WbEvent};
use nexus_workbench::reply_stream::ReplyStreaming;
use nexus_workbench::session_feed::Moved;

use super::CodeEvent;
use super::session_drafts::Drafts;
use super::session_list::SessionList;
use crate::code::{CodeReader, Transcript};
use crate::stream::{self, DraftSource, DraftStore};

/// How many sessions are followed at once: the last ones read. A session in one more window is read from the store.
const AT_ONCE: usize = 4;

/// An event's number, its time and itself.
type Event = (i64, i64, WbEvent);

/// What the log has for a view.
enum Told {
    /// Nothing came after what the view has.
    Same,
    Events(Vec<Event>),
}

/// The sessions this app follows, and its connection to the engine.
pub struct SessionLogs {
    engine: OnceLock<Engine>,
    /// The person's "Show replies".
    replies: AtomicU8,
    /// Zero of the clock of [`Drafts`].
    since: Instant,
    state: Mutex<State>,
    /// The list of all sessions (`session_list.rs`).
    pub(super) list: SessionList,
}

struct Engine {
    runtime: tokio::runtime::Handle,
    tell: Box<dyn Fn(CodeEvent) + Send + Sync>,
    /// Where this app's own workbench says what moves. None: the service has its own.
    news: Option<InApp>,
}

#[derive(Default)]
struct State {
    /// Opens the connection, for the first session. It holds the workbench, whose host holds these logs, so it goes
    /// with its use or with the runner.
    connect: Option<Box<dyn FnOnce() -> Client + Send>>,
    client: Option<Client>,
    logs: HashMap<String, Log>,
    /// The followed sessions, the last one read at the end.
    read: VecDeque<String>,
    /// Tells one watch of a session from the next.
    watches: u64,
    /// The sessions with a call on its way that can take a while, such as a message, once for each call.
    sending: Vec<String>,
}

struct Log {
    watch: u64,
    task: tokio::task::AbortHandle,
    /// Every event from here on is held, once the log is live.
    start: i64,
    events: BTreeMap<i64, (i64, WbEvent)>,
    /// The events the protocol left out. The store has them.
    gaps: BTreeSet<i64>,
    /// The engine said that all of the session is here, so the log and its text are the source.
    live: bool,
    /// The engine ended the watch, so it is not asked again.
    refused: bool,
    drafts: Drafts,
    /// The turns of the messages that wait, the next one first. None: the engine does not say.
    waiting: Option<Vec<String>>,
}

impl Drop for Log {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Log {
    /// Takes what the store said: every event from the first of `page` to the end of the session then.
    fn take_page(&mut self, page: &[Event]) {
        let (Some(first), Some(last)) = (page.first(), self.last()) else {
            return;
        };
        if first.0 > last + 1 {
            self.events.clear();
            self.start = first.0;
        }
        self.start = self.start.min(first.0);
        for (seq, at, event) in page {
            self.gaps.remove(seq);
            self.events.insert(*seq, (*at, event.clone()));
        }
    }

    /// The number of the last event. None: no event is held.
    fn last(&self) -> Option<i64> {
        self.events.last_key_value().map(|(seq, _)| *seq)
    }
}

impl Default for SessionLogs {
    fn default() -> Self {
        SessionLogs {
            engine: OnceLock::new(),
            replies: AtomicU8::new(ReplyStreaming::default().to_u8()),
            since: Instant::now(),
            state: Mutex::default(),
            list: SessionList::default(),
        }
    }
}

impl SessionLogs {
    /// The engine is this app's own workbench.
    pub(super) fn serve_here(
        &self,
        api: Api,
        runtime: &tokio::runtime::Handle,
        tell: impl Fn(CodeEvent) + Send + Sync + 'static,
    ) {
        let news = InApp::default();
        let (engine, on) = (news.clone(), runtime.clone());
        let connect = move || {
            let (transport, connections) = pair();
            // Only this app holds the other end. The token is for the shape of the hello.
            let token = Client::new_key();
            on.spawn_boxed(serve(connections, engine, api, token.clone()));
            connected(token, transport, &on)
        };
        let engine = Engine {
            runtime: runtime.clone(),
            tell: Box::new(tell),
            news: Some(news),
        };
        self.reach(engine, Box::new(connect));
    }

    /// The engine is the background service.
    pub(super) fn serve_from(
        &self,
        service: LocalService,
        runtime: &tokio::runtime::Handle,
        tell: impl Fn(CodeEvent) + Send + Sync + 'static,
    ) {
        let on = runtime.clone();
        let connect = move || connected(AtService(service.clone()), AtService(service), &on);
        let engine = Engine {
            runtime: runtime.clone(),
            tell: Box::new(tell),
            news: None,
        };
        self.reach(engine, Box::new(connect));
    }

    /// The connection to this computer's engine, for a call. None: it is not up now, or the runner is going, so the
    /// call goes the older way. The first one opens it.
    pub fn client(&self) -> Option<Client> {
        self.state().client().filter(|client| client.status() == Status::Up)
    }

    /// The connection, up or not, and where its tasks run. None: there is no engine, or the runner is going.
    pub(super) fn connection(&self) -> Option<(Client, tokio::runtime::Handle)> {
        let runtime = self.engine.get()?.runtime.clone();
        Some((self.state().client()?, runtime))
    }

    fn reach(&self, engine: Engine, connect: Box<dyn FnOnce() -> Client + Send>) {
        assert!(self.engine.set(engine).is_ok(), "one engine for one runner");
        self.state().connect = Some(connect);
    }

    pub(super) fn show_replies(&self, mode: ReplyStreaming) {
        self.replies.store(mode.to_u8(), Ordering::Relaxed);
    }

    fn mode(&self) -> ReplyStreaming {
        ReplyStreaming::from_u8(self.replies.load(Ordering::Relaxed))
    }

    fn now(&self) -> u64 {
        u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn tell(&self, event: CodeEvent) {
        if let Some(engine) = self.engine.get() {
            (engine.tell)(event);
        }
    }

    /// A message or another call that can take a while goes to session `id` ([`SessionLogs::sent`] ends it).
    pub(super) fn sends(&self, id: &str) {
        self.state().sending.push(id.to_owned());
    }

    pub(super) fn sent(&self, id: &str) {
        let mut state = self.state();
        if let Some(at) = state.sending.iter().position(|one| one == id) {
            state.sending.swap_remove(at);
        }
    }

    pub(super) fn is_sending(&self, id: &str) -> bool {
        self.state().sending.iter().any(|one| one == id)
    }

    /// The turns of the messages that wait in session `id`, the next one first. None: not known now.
    pub(super) fn waiting(&self, id: &str) -> Option<Vec<String>> {
        self.state().logs.get(id).filter(|log| log.live)?.waiting.clone()
    }

    /// The last event of session `id` that `of` takes something from. None: there is none here.
    pub(super) fn last_event<T>(&self, id: &str, of: impl Fn(&WbEvent) -> Option<T>) -> Option<T> {
        let state = self.state();
        let events = &state.logs.get(id)?.events;
        events.values().rev().find_map(|(_, event)| of(event))
    }

    pub(super) fn news(&self) -> Option<&InApp> {
        self.engine.get()?.news.as_ref()
    }

    /// What [`nexus_workbench::Host::moved`] hears.
    pub(super) fn moved(&self, moved: Moved) {
        if let Some(news) = self.news() {
            news.moved(moved);
        }
    }

    /// What [`nexus_workbench::Host::emit`] hears.
    pub(super) fn emitted(&self, emit: &Emit) {
        if let Some(news) = self.news() {
            news.emitted(emit);
        }
    }

    /// Whether the text of `delta`, an older push, is not to be used: the engine tells its session's text. Only the
    /// older push says that the agent took a text back, so that is heard here.
    pub(super) fn has_text_of(&self, delta: &Delta) -> bool {
        let mut state = self.state();
        let Some(log) = state.logs.get_mut(&delta.thread_id).filter(|log| log.live) else {
            return false;
        };
        if matches!(delta.update(), DeltaUpdate::Withdraw) {
            let (id, parent) = (&delta.id, delta.parent.as_deref());
            log.drafts.take_back(id, parent);
            if stream::retire_from(&DraftSource::Engine, &delta.thread_id, DraftTarget::Item { id, parent }) {
                self.tell(CodeEvent::Streamed);
            }
        }
        true
    }

    /// Session `id` from event `start` to its end, for a view that has it up to event `seen`: [`CodeReader::transcript`]
    /// from whichever source is good. None: the view has it all.
    pub fn transcript(
        self: &Arc<Self>,
        reader: &CodeReader,
        id: &str,
        start: Option<i64>,
        older: bool,
        seen: Option<i64>,
    ) -> Result<Option<Transcript>, String> {
        if !older
            && let Some(start) = start
            && let Some(told) = self.told(id, start, seen)
        {
            return match told {
                Told::Same => Ok(None),
                Told::Events(events) => reader.fold_transcript(id, events).map(Some),
            };
        }
        if !older && seen.is_some_and(|seen| !reader.has_events_after(id, seen)) {
            return Ok(None);
        }
        let events = reader.events(id, start, older)?;
        self.follow(id, &events);
        reader.fold_transcript(id, events).map(Some)
    }

    /// What the engine told of the session. None: the store has to say.
    fn told(&self, id: &str, start: i64, seen: Option<i64>) -> Option<Told> {
        let mut state = self.state();
        let log = state.logs.get(id)?;
        let last = log.last()?;
        let whole = log.live && log.start <= start && log.gaps.range(start..).next().is_none();
        if !whole || seen.is_some_and(|seen| seen > last) {
            return None;
        }
        let told = if seen == Some(last) {
            Told::Same
        } else {
            let held = log.events.range(start..);
            Told::Events(held.map(|(seq, (at, event))| (*seq, *at, event.clone())).collect())
        };
        state.just_read(id);
        Some(told)
    }

    /// Goes on with session `id` over the protocol after `page`, which the store has up to the session's last event.
    fn follow(self: &Arc<Self>, id: &str, page: &[Event]) {
        let Some(engine) = self.engine.get() else { return };
        let mut state = self.state();
        if let Some(log) = state.logs.get_mut(id) {
            if !log.refused {
                log.take_page(page);
            }
        } else if let (Some(first), Some(last)) = (page.first(), page.last()) {
            let Some(client) = state.client() else { return };
            let after = Seq(u64::try_from(last.0).unwrap_or(0));
            let watch = client.watch_session(id, after);
            state.watches += 1;
            let number = state.watches;
            let read = read(
                Arc::downgrade(self),
                id.to_owned(),
                number,
                watch,
                client.status_changes(),
            );
            let mut log = Log {
                watch: number,
                task: engine.runtime.spawn_boxed(read).abort_handle(),
                start: first.0,
                events: BTreeMap::new(),
                gaps: BTreeSet::new(),
                live: false,
                refused: false,
                drafts: Drafts::default(),
                waiting: None,
            };
            log.events
                .extend(page.iter().map(|(seq, at, event)| (*seq, (*at, event.clone()))));
            state.logs.insert(id.to_owned(), log);
        }
        state.just_read(id);
    }

    /// Takes the next thing of watch `number` of session `id`. False: it was the last one.
    fn take(&self, id: &str, number: u64, next: Next) -> bool {
        let mut state = self.state();
        let Some(log) = state.logs.get_mut(id).filter(|log| log.watch == number) else {
            return false;
        };
        match next {
            Next::Due => {}
            Next::Status(Status::Up | Status::Connecting) => {}
            // The engine is away. It says where the session stands once it is back.
            Next::Status(Status::Waiting { .. } | Status::Stopped { .. } | Status::Closed) => self.not_live(id, log),
            Next::Item(None | Some(WatchItem::Restarted(_))) => {
                self.not_live(id, log);
                state.forget(id);
                return false;
            }
            Next::Item(Some(WatchItem::Ended(_) | WatchItem::Push(SessionPush::Ended(_)))) => {
                self.not_live(id, log);
                log.refused = true;
                log.events.clear();
                return false;
            }
            Next::Item(Some(WatchItem::Started { .. } | WatchItem::Push(SessionPush::Lagged(_)))) => {
                self.not_live(id, log);
            }
            Next::Item(Some(WatchItem::Push(SessionPush::Events(events)))) => {
                take_events(id, log, events);
                if log.live {
                    self.tell(CodeEvent::SessionLog(id.to_owned()));
                }
            }
            Next::Item(Some(WatchItem::Push(SessionPush::Live(now)))) => {
                log.live = true;
                log.waiting = now.queue.map(turns);
                forget_text(id);
                log.drafts.begin(self.mode(), now.partials, self.now());
                self.tell(CodeEvent::SessionLog(id.to_owned()));
                self.tell(CodeEvent::Streamed);
            }
            Next::Item(Some(WatchItem::Push(SessionPush::Delta(push)))) if log.live => {
                log.drafts.take(self.mode(), push.delta, self.now());
            }
            // The words of the messages that wait, and the prompts, are in the events of a code session.
            Next::Item(Some(WatchItem::Push(SessionPush::Queue(now)))) => log.waiting = Some(turns(now.queue)),
            Next::Item(Some(WatchItem::Push(SessionPush::Delta(_) | SessionPush::Requests(_)))) => {}
        }
        self.show_text(id, log);
        true
    }

    /// Gives the windows the text that shows now and that they do not have.
    fn show_text(&self, id: &str, log: &mut Log) {
        if !log.live {
            return;
        }
        let mut changed = false;
        for delta in log.drafts.news(id, self.now()) {
            // It did not fit what the windows hold, such as after an older push that was on its way: say all of it.
            changed |= stream::delta_from(&DraftSource::Engine, &delta)
                || log
                    .drafts
                    .whole(id, &delta.id, delta.parent.as_deref())
                    .is_some_and(|whole| stream::delta_from(&DraftSource::Engine, &whole));
        }
        if changed {
            self.tell(CodeEvent::Streamed);
        }
    }

    /// The store and the older pushes are the source of session `id` until the engine says that it is live.
    fn not_live(&self, id: &str, log: &mut Log) {
        if std::mem::take(&mut log.live) {
            log.drafts = Drafts::default();
            stream::retire_from(&DraftSource::Engine, id, DraftTarget::All);
            self.tell(CodeEvent::SessionLog(id.to_owned()));
            self.tell(CodeEvent::Streamed);
        }
    }

    /// How long until held text shows.
    fn wait(&self, id: &str, number: u64) -> Option<Duration> {
        let state = self.state();
        let log = state.logs.get(id).filter(|log| log.watch == number && log.live)?;
        let now = self.now();
        let due = log.drafts.wake_at(now)?;
        Some(Duration::from_millis(due.saturating_sub(now)))
    }

    /// Who may see what changed, such as after a sign-in: nothing of the sessions stays. True when text went.
    pub(super) fn leave(&self) -> bool {
        self.list.leave();
        let mut state = self.state();
        state.logs.clear();
        state.read.clear();
        stream::clear_source(&DraftSource::Engine)
    }

    /// The service is there and has this app's sign-in. It may be a new one with a new token, and it can show what it
    /// refused before.
    pub(super) fn engine_ready(&self) {
        self.list.engine_ready();
        let mut state = self.state();
        state.logs.retain(|_, log| !log.refused);
        match &state.client {
            Some(client) => client.reconnect(),
            // Opened now, so the first call finds it up and does not go the older way.
            None => drop(state.client()),
        }
    }

    /// The runner goes, and its workbench with it.
    pub(super) fn close(&self) {
        self.leave();
        let mut state = self.state();
        state.connect = None;
        if let Some(client) = state.client.take() {
            client.close();
        }
    }
}

impl State {
    /// The connection. None: the runner is going.
    fn client(&mut self) -> Option<Client> {
        if let Some(connect) = self.connect.take() {
            self.client = Some(connect());
        }
        self.client.clone()
    }

    /// Keeps the last [`AT_ONCE`] sessions read. One that is read again goes on from the store.
    fn just_read(&mut self, id: &str) {
        self.read.retain(|one| one != id);
        self.read.push_back(id.to_owned());
        while self.read.len() > AT_ONCE {
            if let Some(oldest) = self.read.front().cloned() {
                self.forget(&oldest);
                stream::retire_from(&DraftSource::Engine, &oldest, DraftTarget::All);
            }
        }
    }

    fn forget(&mut self, id: &str) {
        self.logs.remove(id);
        self.read.retain(|one| one != id);
    }
}

/// Puts new events in the log, and drops the text they replace.
fn take_events(id: &str, log: &mut Log, page: SessionEvents) {
    for stored in page.events {
        let Ok(seq) = i64::try_from(stored.seq.0) else { continue };
        let EventBody::Known(event) = stored.event else {
            // The store may have read it meanwhile.
            if !log.events.contains_key(&seq) {
                log.gaps.insert(seq);
            }
            continue;
        };
        if let Some(boundary) = DraftBoundary::of(&event) {
            log.drafts.retire(boundary.target);
            stream::retire_from(&DraftSource::Engine, id, boundary.target);
        }
        log.events.insert(seq, (millis(&stored.at), *event));
    }
}

fn turns(queue: Vec<QueuedMessage>) -> Vec<String> {
    queue.into_iter().map(|message| message.turn).collect()
}

/// Drops what any source streamed of session `id`.
fn forget_text(id: &str) {
    let store = DraftStore::Local;
    if let Ok(mut streams) = stream::streams().lock()
        && let Some(revision) = streams.thread_prefix_revision(&store, id)
    {
        streams.discard_thread(&store, id, revision);
    }
}

pub(super) fn millis(time: &Time) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&time.0).map_or(0, |time| time.timestamp_millis())
}

/// What a followed session hears.
#[expect(clippy::large_enum_variant, reason = "one is made, read and dropped at a time")]
enum Next {
    Item(Option<WatchItem<SessionPush>>),
    Status(Status),
    /// Held text is due.
    Due,
}

/// Reads one watch until it ends. The logs do not live on for it.
async fn read(
    logs: Weak<SessionLogs>,
    id: String,
    number: u64,
    mut watch: Watch<SessionPush>,
    statuses: impl Stream<Item = Status> + Send + 'static,
) {
    let mut statuses = Box::pin(statuses);
    loop {
        let Some(wait) = logs.upgrade().map(|logs| logs.wait(&id, number)) else {
            return;
        };
        let due = async {
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => std::future::pending().await,
            }
        };
        let next = tokio::select! {
            // A drop is heard before what the next connection says.
            biased;
            Some(status) = statuses.next() => Next::Status(status),
            item = watch.next() => Next::Item(item),
            () = due => Next::Due,
        };
        if !logs.upgrade().is_some_and(|logs| logs.take(&id, number, next)) {
            return;
        }
    }
}

fn connected(tokens: impl Tokens, transport: impl Transport, runtime: &tokio::runtime::Handle) -> Client {
    let config = Config::new("desktop", env!("CARGO_PKG_VERSION"), tokens);
    let (client, driver) = Client::new(config, transport, TokioRuntime::default());
    runtime.spawn_boxed(driver.run());
    client
}

/// Serves this app's own connections until its client is gone.
async fn serve(mut connections: MemoryServer, engine: InApp, api: Api, token: String) {
    while let Some(connection) = connections.next().await {
        let (frames, answer) = connection.split();
        let say = move |said| {
            answer(match said {
                Said::Text(text) => Incoming::Text(text),
                Said::Alive => Incoming::Activity,
                Said::Closed(code) => Incoming::Closed(code),
            });
        };
        engine.serve(api.clone(), token.clone(), frames, say).await;
    }
}

/// The background service, wherever the running one listens. This never starts one.
struct AtService(LocalService);

impl Tokens for AtService {
    fn token(&self, _: bool) -> BoxFuture<Result<String, String>> {
        let service = self.0.clone();
        Box::pin(async move { Ok(service.access().await?.token) })
    }
}

impl Transport for AtService {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let service = self.0.clone();
        Box::pin(async move {
            let access = service.access().await?;
            #[cfg(unix)]
            let transport = nexus_protocol_client::transport::UnixTransport::new(access.socket);
            #[cfg(not(unix))]
            let transport =
                nexus_protocol_client::transport::TokioTransport::new(format!("ws://127.0.0.1:{}", access.port))?;
            transport.open().await
        })
    }
}

#[cfg(test)]
#[path = "session_logs_tests.rs"]
pub(crate) mod tests;
