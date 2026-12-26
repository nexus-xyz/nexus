//! A session's log and text, from this app's own workbench with an agent the test plays, and from an engine that the
//! test plays, for what goes wrong.

use std::path::Path;

use nexus_protocol_client::transport::{ServerSide, pair_that_answers_pings};
use nexus_workbench::core_test::{Facts, PlayedSession};
use nexus_workbench::event::ThreadSummary;
use nexus_workbench::{Config, Workbench};
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::{GpuiHost, GpuiMachine, fixture_host};
use super::*;
use crate::code::CodeStore;
use crate::machines::tests::until;

pub(crate) const SCOPE: &str = "gateway|session-logs";

/// This app with its store in a folder and one running session.
pub(crate) struct App {
    host: Arc<GpuiHost>,
    pub(crate) api: Api,
    pub(crate) session: PlayedSession,
    store: CodeStore,
    pub(crate) reader: CodeReader,
    id: &'static str,
    _kept: Option<crate::local_store::Kept>,
    root: tempfile::TempDir,
}

pub(crate) fn event(event: Value) -> WbEvent {
    serde_json::from_value(event).expect("an event")
}

fn text(id: &str, text: &str) -> WbEvent {
    event(json!({"kind": "text", "id": id, "text": text, "parent": null}))
}

fn machine(host: &Arc<GpuiHost>, home: &Path) -> Arc<GpuiMachine> {
    Arc::new(GpuiMachine {
        host: host.clone(),
        home: home.to_path_buf(),
    })
}

impl App {
    pub(crate) fn new(id: &'static str) -> App {
        let root = tempfile::tempdir().expect("a folder");
        let store = nexus_workbench::app_store::open(root.path(), true).expect("a store");
        let kept = crate::local_store::keep(root.path(), &store).expect("the store's readers");
        let host = Arc::new(fixture_host(Arc::new(|| None)));
        host.swap_draft_scope(SCOPE, || {});
        let config = Config {
            scope: SCOPE.into(),
            ..Config::default()
        };
        let workbench = Workbench::new(store, host.clone(), config).expect("a workbench");
        let facts = Facts {
            id: id.into(),
            title: id.into(),
            scope: SCOPE.into(),
            folder: root.path().to_path_buf(),
            ..Facts::default()
        };
        let events = [
            event(json!({"kind": "user", "text": "Go"})),
            event(json!({"kind": "turnStart", "turnId": "tu_1"})),
        ];
        let session = workbench.play_session(&facts, &events).expect("a session");
        let store = CodeStore::open_in(root.path(), SCOPE)
            .expect("the store opens")
            .expect("a store");
        App {
            api: Api::new(workbench, machine(&host, root.path())),
            host,
            session,
            reader: store.reader(),
            store,
            id,
            _kept: kept,
            root,
        }
    }

    /// The session as the sidebar reads it.
    pub(crate) fn summary(&self) -> ThreadSummary {
        self.store.summary(self.id).expect("a read").expect("the session")
    }

    /// The folder of the app's store.
    pub(crate) fn folder(&self) -> &Path {
        self.root.path()
    }

    pub(crate) fn api(&self) -> &Api {
        &self.api
    }

    pub(crate) fn logs(&self) -> &Arc<SessionLogs> {
        &self.host.session_logs
    }

    /// The engine is this app's own workbench.
    pub(crate) fn serves(&self, replies: ReplyStreaming) {
        let runtime = tokio::runtime::Handle::current();
        self.host.follow_sessions(replies, |logs, tell| {
            logs.serve_here(self.api.clone(), &runtime, tell);
        });
    }

    /// The engine is one the test plays.
    pub(crate) fn is_served(&self) -> MemoryServer {
        let (transport, connections) = pair_that_answers_pings();
        let runtime = tokio::runtime::Handle::current();
        let connect = {
            let runtime = runtime.clone();
            move || connected("t".to_owned(), transport, &runtime)
        };
        let engine = Engine {
            runtime,
            tell: Box::new(|_| {}),
            news: None,
        };
        self.logs().reach(engine, Box::new(connect));
        connections
    }

    /// Opens the session, as a window does.
    pub(crate) fn opens(&self) -> Transcript {
        let read = self.logs().transcript(&self.reader, self.id, None, false, None);
        read.expect("a read").expect("a transcript")
    }

    /// The last event of the log. None: the store is the source.
    fn told(&self) -> Option<i64> {
        match self.logs().told(self.id, 1, None)? {
            Told::Events(events) => events.last().map(|event| event.0),
            Told::Same => None,
        }
    }

    fn shows(&self) -> Option<String> {
        stream::text(&DraftStore::Local, self.id)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.logs().close();
        stream::clear_store(&DraftStore::Local);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_session_goes_on_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("logs-1");
    app.serves(ReplyStreaming::Word);
    let opened = app.opens();
    assert_eq!((opened.start, opened.last), (Some(1), 2));
    until("the live session", || app.told() == Some(2)).await;
    // The view has it all: no read.
    let same = app.logs().transcript(&app.reader, app.id, Some(1), false, Some(2));
    assert!(same.expect("a read").is_none());

    app.session.streams("m1", None, "So far").expect("text");
    until("the text", || app.shows().as_deref() == Some("So far")).await;
    let source = |id: &str| {
        let streams = stream::streams().lock().expect("the streams");
        streams.thread_source(&DraftStore::Local, id).cloned()
    };
    assert_eq!(source(app.id), Some(DraftSource::Engine), "not the older push");
    app.session.streams("m1", None, "So far so").expect("text");
    until("more text", || app.shows().as_deref() == Some("So far so")).await;

    app.session.does(text("m1", "So far so good")).expect("an event");
    until("the event", || app.told() == Some(3)).await;
    assert_eq!(app.shows(), None, "the event replaced the text");
    // The log says what the store says.
    let read = app.logs().transcript(&app.reader, app.id, Some(1), false, Some(2));
    let (told, stored) = (
        read.expect("a read").expect("a transcript"),
        app.reader.transcript(app.id, Some(1), false).expect("a transcript"),
    );
    assert_eq!((told.start, told.last), (stored.start, stored.last));
    assert_eq!(told.blocks, stored.blocks);

    // Another organization: nothing stays, and the next read opens the session again.
    app.session.streams("m2", None, "More").expect("text");
    until("the next text", || app.shows().as_deref() == Some("More")).await;
    app.host.swap_draft_scope("gateway|another", || {});
    assert_eq!((app.told(), app.shows()), (None, None));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_shows_as_the_person_chose() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("logs-2");
    app.serves(ReplyStreaming::Paragraph);
    app.opens();
    until("the live session", || app.told().is_some()).await;
    app.session.streams("m1", None, "One.\n\nTwo is not d").expect("text");
    until("a paragraph", || app.shows().is_some()).await;
    let shown = app.shows().expect("text");
    assert!(shown.starts_with("One.") && !shown.contains("Two"), "{shown:?}");
    until("the held text", || {
        app.shows().is_some_and(|text| text.contains("Two is not d"))
    })
    .await;
    app.session
        .does(text("m1", "One.\n\nTwo is not done."))
        .expect("an event");
    until("the event", || app.told() == Some(3)).await;

    app.logs().show_replies(ReplyStreaming::Whole);
    app.session.streams("m2", None, "One.\n\nTwo.\n\n").expect("text");
    app.session.takes_back("m2").expect("text");
    app.session.does(text("m3", "Done.")).expect("an event");
    until("the event", || app.told() == Some(4)).await;
    assert_eq!(app.shows(), None);
}

pub(crate) fn hello() -> Value {
    hello_with(&["sessions"])
}

pub(crate) fn hello_with(features: &[&str]) -> Value {
    json!({"hello": {
        "protocol": 2, "server": {"kind": "engine", "version": "1", "connection": "co_1"},
        "features": features, "auth": null, "now": "2026-12-22T07:00:00Z",
        "limits": {
            "frameBytes": 100_000, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1,
            "reconnectMaxMs": 1,
        },
    }})
}

/// The played engine's side, once it took the hello and the watch from event `after`.
pub(crate) async fn watched(connections: &mut MemoryServer, id: &str, after: u64) -> ServerSide {
    watched_on(connections, id, after, hello()).await
}

/// The same, on an engine that says `hello`.
pub(crate) async fn watched_on(connections: &mut MemoryServer, id: &str, after: u64, hello: Value) -> ServerSide {
    let connection = tokio::time::timeout(Duration::from_secs(5), connections.next()).await;
    let mut side = connection.expect("in time").expect("a connection");
    side.receive().await.expect("the hello");
    side.send(Incoming::Text(hello.to_string()));
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(call["call"], "watchSession");
    assert_eq!(call["args"], json!({"session": id, "after": after}));
    side.send(Incoming::Text(
        json!({"id": call["id"], "ok": {"sub": 1, "head": after}}).to_string(),
    ));
    side
}

fn push(side: &ServerSide, event: &str, payload: Value) {
    side.send(Incoming::Text(
        json!({"event": event, "sub": 1, "payload": payload}).to_string(),
    ));
}

pub(crate) fn live(side: &ServerSide, id: &str, head: u64, partials: Value) {
    let live = json!({"session": id, "head": head, "partials": partials, "prompts": [], "turn": null});
    push(side, "sessionLive", live);
}

fn says(side: &ServerSide, id: &str, seq: u64, event: Value) {
    let stored = json!({"seq": seq, "at": "2026-12-22T07:00:00Z", "event": event});
    push(side, "sessionEvents", json!({"session": id, "events": [stored]}));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_store_is_the_source_while_the_engine_is_away() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("logs-3");
    let mut connections = app.is_served();
    app.opens();
    let side = watched(&mut connections, app.id, 2).await;
    assert_eq!(app.told(), None, "not live yet");
    live(&side, app.id, 2, json!([{"id": "m1", "text": "So far"}]));
    until("the text", || app.shows().as_deref() == Some("So far")).await;
    assert_eq!(app.told(), Some(2));

    // It drops: the text goes, and an event of meanwhile comes from the store.
    drop(side);
    let mut side = watched(&mut connections, app.id, 2).await;
    until("the drop", || app.told().is_none() && app.shows().is_none()).await;
    app.session.does(text("m1", "So far so good")).expect("an event");
    let read = app.logs().transcript(&app.reader, app.id, Some(1), false, Some(2));
    assert_eq!(read.expect("a read").expect("a transcript").last, 3);

    // It is back, and says the same event.
    says(
        &side,
        app.id,
        3,
        json!({"kind": "text", "id": "m1", "text": "So far so good", "parent": null}),
    );
    live(&side, app.id, 3, json!([]));
    until("the live session", || app.told() == Some(3)).await;

    // It refuses: the store goes on, and it is not asked again until it is ready again.
    let error = json!({"type": "permission_error", "code": "access_revoked", "message": "No access."});
    push(&side, "subscriptionEnded", json!({"error": error}));
    until("the end", || app.told().is_none()).await;
    app.session.does(text("m2", "More")).expect("an event");
    let read = app.logs().transcript(&app.reader, app.id, Some(1), false, Some(3));
    assert_eq!(read.expect("a read").expect("a transcript").last, 4);
    let next = tokio::time::timeout(Duration::from_millis(100), side.receive()).await;
    assert!(next.is_err(), "{next:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_event_the_protocol_left_out_comes_from_the_store() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("logs-4");
    let mut connections = app.is_served();
    app.opens();
    let side = watched(&mut connections, app.id, 2).await;
    live(&side, app.id, 2, json!([]));
    until("the live session", || app.told() == Some(2)).await;
    app.session.does(text("m1", "Long")).expect("an event");
    says(
        &side,
        app.id,
        3,
        json!({"kind": "omitted", "bytes": 300_000, "reason": "Too large."}),
    );
    until("the gap", || app.told().is_none()).await;
    let read = app.logs().transcript(&app.reader, app.id, Some(1), false, Some(2));
    let read = read.expect("a read").expect("a transcript");
    let stored = app.reader.transcript(app.id, Some(1), false).expect("a transcript");
    assert_eq!(read.blocks, stored.blocks);
    assert_eq!(app.told(), Some(3), "the store filled the gap");
}

/// Else the first call after a launch, such as a new session, finds no connection and goes the older way.
#[tokio::test]
async fn the_connection_opens_when_the_service_is_ready() {
    let app = App::new("ready");
    let mut connections = app.is_served();
    app.logs().engine_ready();
    let opened = tokio::time::timeout(Duration::from_secs(5), connections.next()).await;
    assert!(opened.expect("in time").is_some());
}
