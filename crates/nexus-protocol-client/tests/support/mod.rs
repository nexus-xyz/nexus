//! Plays a conformance scenario through the real client.
//!
//! A scenario speaks in frames, and an app speaks in calls and subscriptions. [`ClientTarget`] stands between them:
//! it does each frame the scenario sends through the client's own API, and writes what the client's API gives back as
//! the frames the scenario expects. The client's frames go to the server only when the scenario sends the same one,
//! so a scenario also checks each frame the client writes, and each `after` it resumes from.

use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use futures::{Stream, StreamExt};
use nexus_protocol::agents::AgentsChanged;
use nexus_protocol::conformance::{AsyncTarget, Need, Received, Scenario, Setup, bundled};
use nexus_protocol::engine_update::EngineUpdateChanged;
use nexus_protocol::machines::MachinesChanged;
use nexus_protocol::projects::ProjectsChanged;
use nexus_protocol::pull_requests::PullRequestPush;
use nexus_protocol::schedules::SchedulesChanged;
use nexus_protocol::session::{AccountChanged, SessionPush, SessionsChanged, SubscriptionEnded};
use nexus_protocol::shared_memory::SharedMemoryChanged;
use nexus_protocol::terminals::{TerminalPush, TerminalsChanged};
use nexus_protocol::wire::{Bytes, Seq};
use nexus_protocol::workspace::SessionChanges;
use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, Socket, Transport, pair};
use nexus_protocol_client::{BoxFuture, CallError, Client, Config, Runtime, Status, Watch, WatchItem};
use serde::Serialize;
use serde_json::{Map, Value, json};

/// The scenarios this target does not play: work that an app does for the agent. Take a name out when it does.
const NOT_YET: [&str; 6] = [
    "tools-list",
    "ui-prompt",
    "ui-ends",
    "ui-who-answers",
    "browser-request",
    "video-request",
];

/// Every scenario but [`NOT_YET`]. That list holds exactly the scenarios that need what the client lacks.
pub fn scenarios() -> Vec<Scenario> {
    let (skipped, played): (Vec<Scenario>, Vec<Scenario>) = bundled()
        .expect("scenarios")
        .into_iter()
        .partition(|scenario| scenario.needs.contains(&Need::Tools));
    let skipped: Vec<&str> = skipped.iter().map(|scenario| scenario.name.as_str()).collect();
    assert_eq!(skipped, NOT_YET);
    played
}

/// A clock that stands still: a scenario moves only the server's.
struct Still;

impl Runtime for Still {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn sleep(&self, time: Duration) -> BoxFuture<()> {
        if time.is_zero() {
            Box::pin(std::future::ready(()))
        } else {
            Box::pin(std::future::pending())
        }
    }
}

struct Subscription {
    /// What it follows: the `watch…` call and its arguments, but for where it starts.
    follows: (String, Map<String, Value>),
    /// The id of the scenario's `watch…` call.
    id: Value,
    /// The number the scenario knows it by. A new one each time it starts.
    sub: u32,
    started: bool,
    /// The client watches again by itself, and the scenario did not ask for that yet.
    ahead: bool,
    watch: Watching,
}

/// An item with its push as a name and a payload.
type Named = WatchItem<(&'static str, Value)>;

enum Watching {
    Session(Watch<SessionPush>),
    Changes(Watch<SessionChanges>),
    Sessions(Watch<SessionsChanged>),
    Account(Watch<AccountChanged>),
    Machines(Watch<MachinesChanged>),
    Agents(Watch<AgentsChanged>),
    Projects(Watch<ProjectsChanged>),
    PullRequests(Watch<PullRequestPush>),
    Terminals(Watch<TerminalsChanged>),
    Schedules(Watch<SchedulesChanged>),
    SharedMemory(Watch<SharedMemoryChanged>),
    EngineUpdate(Watch<EngineUpdateChanged>),
    Terminal(Watch<TerminalPush>),
}

impl Watching {
    /// The next item, with a push as its name and its payload.
    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Option<Named>> {
        fn named<P>(item: WatchItem<P>, name: impl Fn(P) -> (&'static str, Value)) -> Named {
            match item {
                WatchItem::Started { after, head } => WatchItem::Started { after, head },
                WatchItem::Push(push) => WatchItem::Push(name(push)),
                WatchItem::Restarted(error) => WatchItem::Restarted(error),
                WatchItem::Ended(error) => WatchItem::Ended(error),
            }
        }
        fn list<P: Serialize>(watch: &mut Watch<P>, event: &'static str, cx: &mut Context<'_>) -> Poll<Option<Named>> {
            watch
                .poll_next_unpin(cx)
                .map(|item| Some(named(item?, |push| (event, json!(push)))))
        }
        match self {
            Watching::Session(watch) => watch.poll_next_unpin(cx).map(|item| {
                Some(named(item?, |push| match push {
                    SessionPush::Events(page) => ("sessionEvents", json!(page)),
                    SessionPush::Live(live) => ("sessionLive", json!(live)),
                    SessionPush::Delta(delta) => ("sessionDelta", json!(delta)),
                    SessionPush::Queue(queue) => ("sessionQueue", json!(queue)),
                    SessionPush::Requests(requests) => ("sessionRequests", json!(requests)),
                    SessionPush::Lagged(lagged) => ("lagged", json!(lagged)),
                    // The client gives an end as `Ended`, never as a push.
                    SessionPush::Ended(ended) => panic!("an end came as a push: {ended:?}"),
                }))
            }),
            Watching::Changes(watch) => list(watch, "sessionChanges", cx),
            Watching::Sessions(watch) => list(watch, "sessionsChanged", cx),
            Watching::Account(watch) => list(watch, "accountChanged", cx),
            Watching::Machines(watch) => list(watch, "machinesChanged", cx),
            Watching::Agents(watch) => list(watch, "agentsChanged", cx),
            Watching::Projects(watch) => list(watch, "projectsChanged", cx),
            Watching::Terminals(watch) => list(watch, "terminalsChanged", cx),
            Watching::PullRequests(watch) => watch.poll_next_unpin(cx).map(|item| {
                Some(named(item?, |push| match push {
                    PullRequestPush::Changed(changed) => ("pullRequestsChanged", json!(changed)),
                    PullRequestPush::News(news) => ("pullRequestNews", json!(news)),
                }))
            }),
            Watching::Schedules(watch) => list(watch, "schedulesChanged", cx),
            Watching::SharedMemory(watch) => list(watch, "sharedMemoryChanged", cx),
            Watching::EngineUpdate(watch) => list(watch, "engineUpdateChanged", cx),
            Watching::Terminal(watch) => watch.poll_next_unpin(cx).map(|item| {
                Some(named(item?, |push| match push {
                    TerminalPush::Output(output) => ("terminalOutput", json!(output)),
                    TerminalPush::Exit(exit) => ("terminalExit", json!(exit)),
                    TerminalPush::Lagged(lagged) => ("lagged", json!(lagged)),
                    TerminalPush::Ended(ended) => panic!("an end came as a push: {ended:?}"),
                }))
            }),
        }
    }
}

type Answer = Result<Map<String, Value>, CallError>;

/// One client, from the scenario's hello to its reconnect.
struct Running {
    client: Client,
    driver: BoxFuture<()>,
    /// Takes the client's later connections.
    server: MemoryServer,
    side: ServerSide,
    /// The server's error to the client's hello.
    refusal: Option<Incoming>,
    status: Status,
    /// The client's frames that the scenario did not send yet.
    held: Vec<Value>,
    /// By the id the scenario gave the call.
    calls: Vec<(Value, BoxFuture<Answer>)>,
    subscriptions: Vec<Subscription>,
}

/// Drives a client over `T` against `nexus_protocol_fake::serve`.
pub struct ClientTarget<T> {
    transport: T,
    setup: Option<Value>,
    socket: Option<Socket>,
    outbox: VecDeque<String>,
    running: Option<Running>,
    received: VecDeque<Received>,
    subs: u32,
    syncs: u64,
}

impl<T: Transport> ClientTarget<T> {
    pub fn new(transport: T) -> Self {
        ClientTarget {
            transport,
            setup: None,
            socket: None,
            outbox: VecDeque::new(),
            running: None,
            received: VecDeque::new(),
            subs: 0,
            syncs: 0,
        }
    }

    fn test(&mut self, action: &str, value: &Value) {
        self.outbox.push_back(json!({"test": {action: value}}).to_string());
    }

    /// Lets the client do all it can, and writes what its API gave as frames.
    fn pump(&mut self) {
        let Some(running) = &mut self.running else {
            return;
        };
        let out = &mut self.received;
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            // It never ends here: the target holds a handle.
            let _ = running.driver.as_mut().poll(&mut cx);
            let before = out.len();
            let status = running.client.status();
            if status != running.status {
                match &status {
                    Status::Up => out.push_back(Received::Frame(json!({"hello": running.client.hello()}))),
                    Status::Stopped { error: Some(error), .. } => {
                        out.push_back(Received::Frame(json!({"error": error})));
                    }
                    _ => {}
                }
                running.status = status;
            }
            running
                .calls
                .retain_mut(|(id, call)| match call.as_mut().poll(&mut cx) {
                    Poll::Ready(answer) => {
                        out.push_back(Received::Frame(match answer {
                            Ok(ok) => json!({"id": id, "ok": ok}),
                            Err(CallError::Refused(error)) => json!({"id": id, "error": error}),
                            Err(other) => json!({"id": id, "clientError": other.to_string()}),
                        }));
                        false
                    }
                    Poll::Pending => true,
                });
            for subscription in &mut running.subscriptions {
                if !subscription.ahead
                    && let Poll::Ready(Some(item)) = subscription.watch.poll(&mut cx)
                {
                    out.push_back(Received::Frame(subscription.frame(item, &mut self.subs)));
                }
            }
            if out.len() == before {
                break;
            }
        }
        while let Some(frame) = running.side.try_receive() {
            running
                .held
                .push(serde_json::from_str(&frame).expect("the client writes JSON"));
        }
    }

    /// A client whose token was refused asks for a fresh one and tries once more before it tells the app. The scenario
    /// says hello once, so its answer serves both.
    fn refuse_again(&mut self, code: u16) {
        let mut cx = Context::from_waker(Waker::noop());
        if let Some(running) = &mut self.running
            && let Some(refusal) = running.refusal.take()
            && let Poll::Ready(Some(side)) = running.server.poll_next_unpin(&mut cx)
        {
            side.send(refusal);
            side.send(Incoming::Closed(Some(code)));
            running.side = side;
            self.pump();
        }
    }

    /// The client's frame that `matches`, which the scenario sends now.
    fn take_held(&mut self, what: &str, matches: impl Fn(&Value) -> bool) -> Value {
        let running = self.running.as_mut().expect("a client");
        let at = running
            .held
            .iter()
            .position(matches)
            .unwrap_or_else(|| panic!("the client did not send {what}: {:?}", running.held));
        running.held.remove(at)
    }

    fn hello(&mut self, hello: &Value) {
        let (transport, mut server) = pair();
        let token = hello["token"].as_str().unwrap_or_default().to_owned();
        let config = Config::new("conformance", "1", token);
        let (client, driver) = Client::new(config, transport, Still);
        let mut driver: BoxFuture<()> = Box::pin(driver.run());
        let mut cx = Context::from_waker(Waker::noop());
        let _ = driver.as_mut().poll(&mut cx);
        let Poll::Ready(Some(side)) = std::pin::Pin::new(&mut server).poll_next(&mut cx) else {
            panic!("the client opens a socket at once");
        };
        self.running = Some(Running {
            status: client.status(),
            client,
            driver,
            server,
            refusal: None,
            side,
            held: Vec::new(),
            calls: Vec::new(),
            subscriptions: Vec::new(),
        });
        self.pump();
        let mut frame = self.take_held("a hello", |frame| frame.get("hello").is_some());
        // The client speaks one version. The scenario that asks for another is about the server's answer.
        frame["hello"]["protocol"] = hello["protocol"].clone();
        // It names no feature either. The server answers some calls only to an app that names theirs.
        if let Some(features) = hello.get("features") {
            frame["hello"]["features"] = features.clone();
        }
        self.outbox.push_back(frame.to_string());
    }

    fn call(&mut self, id: Value, call: &str, args: Map<String, Value>) {
        let running = self.running.as_mut().expect("a hello comes first");
        let mut real = Value::Object(args.clone());
        match call {
            _ if call.starts_with("watch") => {
                let mut from_start = args.clone();
                let after = from_start.remove("after").and_then(|after| after.as_u64());
                let follows = (call.to_owned(), from_start);
                let ahead = running
                    .subscriptions
                    .iter_mut()
                    .find(|subscription| subscription.ahead && subscription.follows == follows);
                if let Some(subscription) = ahead {
                    subscription.ahead = false;
                    subscription.started = false;
                    subscription.id = id;
                } else {
                    let after = after.unwrap_or_default();
                    let named = |name: &str| args[name].as_str().expect("a name").to_owned();
                    let watch = match call {
                        "watchSession" => Watching::Session(running.client.watch_session(named("session"), Seq(after))),
                        "watchTerminal" => Watching::Terminal(running.client.watch_terminal(
                            named("session"),
                            named("terminal"),
                            Bytes(after),
                        )),
                        "watchSessionChanges" => {
                            let args = serde_json::from_value(real.clone()).expect("what to compare with");
                            Watching::Changes(running.client.watch_changes(args))
                        }
                        "watchSessions" => {
                            let filter = serde_json::from_value(real.clone()).expect("a filter");
                            Watching::Sessions(running.client.watch_sessions(filter))
                        }
                        "watchTerminals" => Watching::Terminals(running.client.watch_terminals(named("session"))),
                        "watchAccount" => Watching::Account(running.client.watch_account()),
                        "watchMachines" => Watching::Machines(running.client.watch_machines()),
                        "watchAgents" => {
                            let args = serde_json::from_value(real.clone()).expect("whose agents");
                            Watching::Agents(running.client.watch_agents(args))
                        }
                        "watchProjects" => Watching::Projects(running.client.watch_projects()),
                        "watchPullRequests" => Watching::PullRequests(running.client.watch_pull_requests()),
                        "watchSchedules" => Watching::Schedules(running.client.watch_schedules()),
                        "watchEngineUpdate" => Watching::EngineUpdate(running.client.watch_engine_update()),
                        "watchSharedMemory" => Watching::SharedMemory(running.client.watch_shared_memory()),
                        other => panic!("the client has no {other}"),
                    };
                    running.subscriptions.push(Subscription {
                        watch,
                        follows,
                        id,
                        sub: 0,
                        started: false,
                        ahead: false,
                    });
                }
            }
            "unwatch" => {
                running
                    .subscriptions
                    .retain(|subscription| args["sub"] != subscription.sub);
                self.received.push_back(Received::Frame(json!({"id": id, "ok": {}})));
                // The server's own number, which the client keeps to itself.
                real = Value::Null;
            }
            _ => {
                let answer = running.client.request(call, args);
                running.calls.push((id, Box::pin(answer)));
            }
        }
        self.pump();
        let frame = self.take_held(&format!("{call} with {real}"), |frame| {
            frame["call"] == call && (real.is_null() || frame["args"] == real)
        });
        self.outbox.push_back(frame.to_string());
    }
}

impl Subscription {
    fn frame(&mut self, item: WatchItem<(&'static str, Value)>, subs: &mut u32) -> Value {
        let push = |event: &str, payload: Value| json!({"event": event, "sub": self.sub, "payload": payload});
        match item {
            WatchItem::Started { head, .. } => {
                *subs += 1;
                self.sub = *subs;
                self.started = true;
                json!({"id": self.id, "ok": {"sub": self.sub, "head": head}})
            }
            WatchItem::Push((event, payload)) => {
                let frame = push(event, payload);
                self.ahead |= event == "lagged";
                frame
            }
            WatchItem::Restarted(error) => {
                self.ahead = true;
                json!({"id": self.id, "error": error})
            }
            WatchItem::Ended(error) if self.started => {
                push("subscriptionEnded", json!(SubscriptionEnded { error: *error }))
            }
            WatchItem::Ended(error) => json!({"id": self.id, "error": error}),
        }
    }
}

impl<T: Transport> AsyncTarget for ClientTarget<T> {
    async fn setup(&mut self, setup: &Setup) {
        self.setup = Some(json!(setup));
    }

    async fn connect(&mut self) {
        self.running = None;
        self.received.clear();
        self.outbox.clear();
        let socket = self.transport.open().await;
        self.socket = Some(socket.unwrap_or_else(|error| panic!("the fake server is not there: {error}")));
        if let Some(setup) = self.setup.take() {
            self.test("setup", &setup);
        }
    }

    async fn send(&mut self, frame: Value) {
        if let Some(hello) = frame.get("hello") {
            return self.hello(hello);
        }
        let call = frame["call"].as_str().expect("a call").to_owned();
        let args = frame.get("args").and_then(Value::as_object).cloned();
        self.call(frame["id"].clone(), &call, args.unwrap_or_default());
    }

    async fn receive(&mut self) -> Received {
        // The server answers after all it has for the client: what comes before is the next thing, or nothing is.
        self.syncs += 1;
        let sync = self.syncs;
        self.test("sync", &json!(sync));
        loop {
            if let Some(received) = self.received.pop_front() {
                return received;
            }
            let Some(socket) = &mut self.socket else {
                return Received::Quiet;
            };
            let next = std::future::poll_fn(|cx| socket.poll(cx, &mut self.outbox)).await;
            let next = next.unwrap_or(Incoming::Closed(None));
            if let Incoming::Text(text) = &next
                && let Some(synced) = serde_json::from_str::<Value>(text)
                    .ok()
                    .as_ref()
                    .and_then(|frame| frame.get("synced"))
            {
                if *synced == json!(sync) {
                    return Received::Quiet;
                }
                continue;
            }
            let closed = match &next {
                Incoming::Closed(code) => Some(code.unwrap_or_default()),
                _ => None,
            };
            match (&mut self.running, &next) {
                (Some(running), Incoming::Text(_)) if running.client.hello().is_none() => {
                    running.refusal = Some(next.clone());
                    running.side.send(next);
                }
                (Some(running), _) => running.side.send(next),
                (None, Incoming::Text(text)) => {
                    let frame = serde_json::from_str(text).expect("the server writes JSON");
                    self.received.push_back(Received::Frame(frame));
                }
                (None, _) => {}
            }
            self.pump();
            if let Some(code) = closed {
                self.refuse_again(code);
                self.socket = None;
                if let Some(running) = &self.running {
                    assert_ne!(running.status, Status::Up, "the client saw the close");
                }
                self.received.push_back(Received::Closed(code));
            }
        }
    }

    async fn advance(&mut self, ms: u64) {
        self.test("advance", &json!(ms));
    }

    async fn emit(&mut self, emit: &Value) {
        self.test("emit", emit);
    }

    async fn emit_delta(&mut self, delta: &Value) {
        self.test("emitDelta", delta);
    }

    async fn pause(&mut self) {
        self.test("pause", &Value::Null);
    }

    async fn resume(&mut self) {
        self.test("resume", &Value::Null);
    }
}
