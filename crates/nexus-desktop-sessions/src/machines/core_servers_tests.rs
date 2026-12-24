//! The Commands pane of a server's session: over the core protocol of a real host, beside an older connection that
//! serves no command. An answer with a command in it came over the protocol.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_remote::machine::{Backoff, CORE_FEATURE, Link, Opened};
use nexus_workbench::api::{HostInfo, PROTOCOL};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::super::tests::{Fake, FakeLink, settings, until};
use super::super::*;
use crate::code_run::draft_admission::LOCAL_DRAFT_TEST;
use crate::code_run::local_shells::tests::{App, SESSION};

const TOKEN: &str = "secret";

/// A server's host. Its older connection is `older`, and each further stream reaches `engine`.
struct Host {
    older: FakeLink,
    engine: Arc<nexus_host::server::Server>,
    stop: watch::Sender<bool>,
    /// No further stream opens while false.
    up: AtomicBool,
    asked: AtomicU32,
    /// How many further streams are open now.
    open: Arc<AtomicU32>,
}

impl Host {
    fn new(app: &App, features: &[&str]) -> Arc<Host> {
        let engine = nexus_host::server::Server {
            api: app.api.clone(),
            hub: nexus_host::server::Hub::new(),
            token: TOKEN.into(),
            info: HostInfo {
                version: "9.9.9".into(),
                protocol: PROTOCOL,
                machine: "box".into(),
                org: None,
                features: Vec::new(),
            },
            local: None,
            provision: None,
            shells: None,
            runners: None,
            tools_host: None,
        };
        Arc::new(Host {
            older: FakeLink(Fake::with_features(PROTOCOL, features)),
            engine: Arc::new(engine),
            stop: watch::channel(false).0,
            up: AtomicBool::new(true),
            asked: AtomicU32::new(0),
            open: Arc::default(),
        })
    }

    fn open(&self) -> u32 {
        self.open.load(Ordering::SeqCst)
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Link for Host {
    fn open(&self) -> BoxFuture<'_, Result<Opened, String>> {
        self.older.open()
    }

    fn update(&self) -> BoxFuture<'_, Result<(), String>> {
        self.older.update()
    }

    fn again(&self) -> BoxFuture<'_, Result<Opened, String>> {
        Box::pin(async move {
            self.asked.fetch_add(1, Ordering::SeqCst);
            if !self.up.load(Ordering::SeqCst) {
                return Err("ssh: the connection was refused".into());
            }
            let (client, server) = tokio::io::duplex(1 << 16);
            let serves = nexus_host::server::connection(server, self.engine.clone(), self.stop.subscribe());
            let open = self.open.clone();
            open.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                serves.await;
                open.fetch_sub(1, Ordering::SeqCst);
            });
            Ok(Opened {
                stream: Box::new(client),
                token: TOKEN.into(),
                version: None,
                keep: None,
                protects_running_version: false,
                sign_in: None,
            })
        })
    }
}

/// The app's machines with server `m1`, whose host is `host`.
async fn connected(host: &Arc<Host>) -> Arc<Machines> {
    let link: Arc<dyn Link> = host.clone();
    let links: Links = Arc::new(move |_: &MachineSetting| link.clone());
    let fast = Backoff {
        first: Duration::from_millis(20),
        max: Duration::from_millis(50),
        healthy: Duration::from_secs(60),
    };
    let machines = Machines::new(links, fast, tokio::runtime::Handle::current());
    machines.sync(&settings(&[("m1", "me@box")]));
    let up = || matches!(machines.servers()[0].status, Status::Connected { .. });
    until("the server", up).await;
    machines
}

async fn asks(machines: &Machines, op: &str, args: Value) -> Result<Value, String> {
    let answer = machines.terminal("m1", SESSION, op, args);
    let answer = tokio::time::timeout(Duration::from_secs(10), answer).await;
    answer.expect("in time").expect("an answer")
}

/// Asks for the list until it comes over the protocol: the older connection serves none. The limit is for a test that
/// hangs, not for speed: a busy runner can stop a test for seconds.
async fn lists(machines: &Machines) -> Value {
    let limit = tokio::time::Instant::now() + Duration::from_secs(30);
    while tokio::time::Instant::now() < limit {
        if let Ok(list) = asks(machines, "list", json!({})).await {
            return list;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no list came over the protocol");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_servers_commands_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", false, "one\n");
    let host = Host::new(&app, &[CORE_FEATURE]);
    let machines = connected(&host).await;
    assert_eq!(host.asked(), 0, "nobody looks at a session's commands");

    let list = lists(&machines).await;
    assert_eq!(list[0]["id"], "c1");
    let read = asks(&machines, "read", json!({"id": "c1", "after": 0})).await;
    let bytes: Vec<u8> = serde_json::from_value(read.expect("its output")["bytes"].clone()).expect("bytes");
    assert_eq!(bytes, b"one\n");
    asks(&machines, "take", json!({"id": "c1"}))
        .await
        .expect("the person types");
    app.workbench.agent_types("c1", "ls\n");
    let typed = asks(&machines, "submissions", json!({"id": "c1"})).await;
    assert_eq!(typed, Ok(json!({"inputs": ["ls\n"], "truncated": false})));
    let older = app.workbench.terminal(SESSION, "list", json!({}), true).await;
    assert_eq!(older.expect("the older list")[0]["owner"], "user");
    assert_eq!((host.asked(), host.open()), (1, 1), "one stream for all of it");

    // The person takes the server out of the app.
    machines.sync(&settings(&[]));
    until("the end of the stream", || host.open() == 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_host_gets_no_second_stream() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    let host = Host::new(&app, &[]);
    let machines = connected(&host).await;
    for _ in 0..3 {
        let older = asks(&machines, "list", json!({})).await;
        assert_eq!(older, Err("host_terminal is not served here".into()));
    }
    assert!(
        machines.server_engine("m1").await.is_none(),
        "a start goes the older way"
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(host.asked(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_older_call_answers_while_the_second_stream_is_down() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", false, "");
    let host = Host::new(&app, &[CORE_FEATURE]);
    host.up.store(false, Ordering::SeqCst);
    let machines = connected(&host).await;
    let older = Err("host_terminal is not served here".to_string());
    assert_eq!(asks(&machines, "list", json!({})).await, older);
    until("the refused stream", || host.asked() > 0).await;
    let start = std::time::Instant::now();
    for _ in 0..50 {
        assert_eq!(asks(&machines, "list", json!({})).await, older);
    }
    // The connection waits a second or more between two tries.
    let tries = 2 + u32::try_from(start.elapsed().as_secs()).unwrap_or(u32::MAX);
    assert!(host.asked() <= tries, "{} streams for 50 looks", host.asked());

    host.up.store(true, Ordering::SeqCst);
    assert_eq!(lists(&machines).await[0]["id"], "c1");

    machines.shutdown();
    until("the end of the stream", || host.open() == 0).await;
}
