//! The feeds in GPUI, over a client on GPUI's executor. The test plays the server and moves the clock.
#![cfg(not(target_family = "wasm"))]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use nexus_desktop_protocol::{AccountFeed, GpuiRuntime, SessionFeed, SessionsFeed};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair};
use nexus_protocol_client::{Client, Config};
use nexus_session_store::Phase;
use serde_json::{Value, json};

struct Server {
    connections: MemoryServer,
    side: Option<ServerSide>,
}

impl Server {
    fn start(cx: &mut TestAppContext) -> (Client, Server) {
        let (transport, connections) = pair();
        let config = Config::new("test", "1", "t".to_owned());
        let (client, driver) = Client::new(config, transport, GpuiRuntime::new(cx.executor()));
        cx.executor().spawn(driver.run()).detach();
        let mut server = Server {
            connections,
            side: None,
        };
        server.accept(cx);
        (client, server)
    }

    /// Takes the connection the client opened, and says hello.
    fn accept(&mut self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.side = self.connections.next().now_or_never().flatten();
        assert!(self.side.is_some(), "the client connected");
        assert!(self.frame(cx).get("hello").is_some());
        self.send(
            json!({"hello": {
                "protocol": 2, "server": {"kind": "engine", "version": "1", "connection": "co_1"},
                "features": ["sessions"], "auth": null, "now": "2026-12-21T07:00:00Z",
                "limits": {
                    "frameBytes": 1000, "pingIntervalMs": 20000, "quietTimeoutMs": 45000,
                    "reconnectBaseMs": 1000, "reconnectMaxMs": 30000,
                },
            }}),
            cx,
        );
    }

    fn frame(&mut self, cx: &mut TestAppContext) -> Value {
        cx.run_until_parked();
        let frame = self.side.as_mut().and_then(ServerSide::try_receive).expect("a frame");
        serde_json::from_str(&frame).expect("JSON")
    }

    fn send(&self, frame: Value, cx: &mut TestAppContext) {
        self.incoming(Incoming::Text(frame.to_string()), cx);
    }

    fn incoming(&self, incoming: Incoming, cx: &mut TestAppContext) {
        self.side.as_ref().expect("a connection").send(incoming);
        cx.run_until_parked();
    }

    /// Answers the client's next call, which is `call`. Gives its arguments.
    fn answer(&mut self, call: &str, ok: Value, cx: &mut TestAppContext) -> Value {
        let frame = self.frame(cx);
        assert_eq!(frame["call"], call, "{frame}");
        self.send(json!({"id": frame["id"], "ok": ok}), cx);
        frame["args"].clone()
    }

    fn event(&self, sub: u32, seq: u64, cx: &mut TestAppContext) {
        let event = json!({"seq": seq, "at": "2026-12-21T07:00:00Z", "event": {"kind": "user", "text": "Hi"}});
        let page = json!({"session": "cs_a", "events": [event]});
        self.send(json!({"event": "sessionEvents", "sub": sub, "payload": page}), cx);
    }

    fn live(&self, sub: u32, head: u64, cx: &mut TestAppContext) {
        let live = json!({"session": "cs_a", "head": head, "partials": [], "prompts": [], "turn": null});
        self.send(json!({"event": "sessionLive", "sub": sub, "payload": live}), cx);
    }
}

#[gpui_kit::test]
fn a_view_sees_the_session_change_through_a_reconnect(cx: &mut TestAppContext) {
    let (client, mut server) = Server::start(cx);
    let feed = cx.new(|cx| SessionFeed::new(client, "cs_a", cx));
    let drawn = Rc::new(Cell::new(0));
    let seen = Rc::clone(&drawn);
    let _view = cx.update(|cx| cx.observe(&feed, move |_, _| seen.set(seen.get() + 1)));

    let args = server.answer("watchSession", json!({"sub": 1, "head": 1}), cx);
    assert_eq!(args["after"], 0);
    server.event(1, 1, cx);
    server.live(1, 1, cx);
    feed.read_with(cx, |feed, _| {
        assert_eq!(feed.store().events().len(), 1);
        assert_eq!(*feed.store().phase(), Phase::Live);
    });
    assert!(drawn.get() >= 2, "drawn {} times", drawn.get());

    // The first wait is at most `reconnectBaseMs`. GPUI's timer brings the connection back, and the feed goes on from its last event.
    server.incoming(Incoming::Closed(Some(1012)), cx);
    cx.executor().advance_clock(Duration::from_millis(1000));
    server.accept(cx);
    let args = server.answer("watchSession", json!({"sub": 9, "head": 2}), cx);
    assert_eq!(args["after"], 1);
    feed.read_with(cx, |feed, _| assert_eq!(*feed.store().phase(), Phase::CatchingUp));
    server.event(9, 2, cx);
    server.live(9, 2, cx);
    feed.read_with(cx, |feed, _| {
        assert_eq!(feed.store().events().len(), 2);
        assert_eq!(*feed.store().phase(), Phase::Live);
    });
}

#[gpui_kit::test]
fn an_ended_session_opens_again_only_when_asked(cx: &mut TestAppContext) {
    let (client, mut server) = Server::start(cx);
    let feed = cx.new(|cx| SessionFeed::new(client, "cs_a", cx));
    server.answer("watchSession", json!({"sub": 1, "head": 1}), cx);
    server.event(1, 1, cx);
    let error = json!({"type": "permission_error", "code": "session_not_shared", "message": "Not shared."});
    server.send(
        json!({"event": "subscriptionEnded", "sub": 1, "payload": {"error": error}}),
        cx,
    );
    feed.read_with(cx, |feed, _| {
        assert!(feed.store().events().is_empty());
        assert!(matches!(feed.store().phase(), Phase::Ended(error) if error.code == "session_not_shared"));
    });

    feed.update(cx, |feed, cx| feed.open_again(cx));
    let args = server.answer("watchSession", json!({"sub": 2, "head": 1}), cx);
    assert_eq!(args["after"], 0);
}

#[gpui_kit::test]
fn dropping_a_feed_ends_its_subscription(cx: &mut TestAppContext) {
    let (client, mut server) = Server::start(cx);
    let feed = cx.new(|cx| SessionsFeed::new(&client, WatchSessionsArgs::default(), cx));
    server.answer("watchSessions", json!({"sub": 4}), cx);
    drop(feed);
    // GPUI lets go of an entity at the end of its next update.
    cx.update(|_| {});
    assert_eq!(server.answer("unwatch", json!({}), cx), json!({"sub": 4}));
}

fn projects(feed: &Entity<AccountFeed>, cx: &mut TestAppContext) -> Vec<String> {
    feed.read_with(cx, |feed, _| {
        feed.list()
            .projects()
            .iter()
            .map(|project| project.name.clone())
            .collect()
    })
}

#[gpui_kit::test]
fn the_accounts_projects_follow_the_server_and_stay_through_a_reconnect(cx: &mut TestAppContext) {
    let (client, mut server) = Server::start(cx);
    let feed = cx.new(|cx| AccountFeed::new(&client, cx));
    let push = |sub: u32, reset: bool, projects: Value, removed: Value| {
        let payload = json!({
            "reset": reset, "more": false, "orgs": [], "projects": projects, "removedOrgs": [], "removedProjects": removed,
        });
        json!({"event": "accountChanged", "sub": sub, "payload": payload})
    };
    let website = json!({"id": "pr_1", "name": "website", "org": null});
    server.answer("watchAccount", json!({"sub": 1}), cx);
    server.send(push(1, true, json!([website]), json!([])), cx);
    assert_eq!(projects(&feed, cx), ["website"]);
    let notes = json!({"id": "pr_2", "name": "notes", "org": null});
    server.send(push(1, false, json!([notes]), json!(["pr_1"])), cx);
    assert_eq!(projects(&feed, cx), ["notes"]);

    server.incoming(Incoming::Closed(Some(1012)), cx);
    cx.executor().advance_clock(Duration::from_millis(1000));
    server.accept(cx);
    server.answer("watchAccount", json!({"sub": 7}), cx);
    assert_eq!(
        projects(&feed, cx),
        ["notes"],
        "the old names stay until the new list is here"
    );
    server.send(push(7, true, json!([website]), json!([])), cx);
    assert_eq!(projects(&feed, cx), ["website"]);
}

#[gpui_kit::test]
fn a_server_without_an_account_leaves_no_projects(cx: &mut TestAppContext) {
    let (client, mut server) = Server::start(cx);
    let feed = cx.new(|cx| AccountFeed::new(&client, cx));
    let id = server.frame(cx)["id"].clone();
    let error = json!({"type": "invalid_request_error", "code": "unknown_call", "message": "Not here."});
    server.send(json!({"id": id, "error": error}), cx);
    assert_eq!(projects(&feed, cx), Vec::<String>::new());
    feed.read_with(cx, |feed, _| {
        assert_eq!(feed.ended().map(|error| error.code.as_str()), Some("unknown_call"));
    });
}
