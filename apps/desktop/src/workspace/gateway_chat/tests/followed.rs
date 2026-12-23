//! Answers that began elsewhere, told by a stand-in for the core protocol's server.
use super::{Probe, ask, chat, fixture};
use crate::{
    gateway::{Event, OpenedChat},
    model::Role,
    workspace::Workspace,
};
use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_desktop_protocol::GpuiRuntime;
use nexus_protocol_client::transport::{Incoming, ServerSide, pair};
use nexus_protocol_client::{Client, Config};
use serde_json::{Value, json};

/// The server's side of one connection. It says yes to every call, and keeps the calls.
pub(super) struct Server {
    side: ServerSide,
    pub calls: Vec<Value>,
    /// The last event's number.
    head: u64,
    /// It lists what waits, as a server that takes a window's questions does.
    pub lists: bool,
    /// It takes no file.
    pub refuses_files: bool,
}

impl Server {
    /// Connects `probe`'s windows.
    pub fn start(probe: &Probe, cx: &mut TestAppContext) -> Server {
        Server::with(&["sessions"], probe, cx)
    }

    pub fn with(features: &[&str], probe: &Probe, cx: &mut TestAppContext) -> Server {
        let (transport, mut connections) = pair();
        let config = Config::new("test", "1", "t".to_owned());
        let (client, driver) = Client::new(config, transport, GpuiRuntime::new(cx.executor()));
        cx.executor().spawn(driver.run()).detach();
        cx.run_until_parked();
        let mut side = connections.next().now_or_never().flatten().expect("a connection");
        side.try_receive().expect("the client's hello");
        let hello = json!({"hello": {
            "protocol": 2, "server": {"kind": "gateway", "version": "1", "connection": "co_1"},
            "features": features, "auth": null, "now": "2026-12-22T07:00:00Z",
            "limits": {
                "frameBytes": 1_048_576, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1000,
                "reconnectMaxMs": 30000,
            },
        }});
        side.send(Incoming::Text(hello.to_string()));
        cx.run_until_parked();
        probe.connect(client);
        Server {
            side,
            calls: Vec::new(),
            head: 0,
            lists: false,
            refuses_files: false,
        }
    }

    pub fn answer(&mut self, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        while let Some(frame) = self.side.try_receive() {
            let call: Value = serde_json::from_str(&frame).expect("JSON");
            if let Some(id) = call.get("id") {
                let ok = match call["call"].as_str() {
                    Some("sendSessionMessage") => {
                        let turn = ["tu_mine", "tu_next"][self.called("sendSessionMessage")];
                        json!({"turn": turn, "queued": false})
                    }
                    Some("configureSession") => json!({ "row": row() }),
                    Some("uploadAttachment") if self.refuses_files => {
                        let error =
                            json!({"type": "invalid_request_error", "code": "invalid_request", "message": "No."});
                        self.side
                            .send(Incoming::Text(json!({"id": id, "error": error}).to_string()));
                        self.calls.push(call);
                        cx.run_until_parked();
                        continue;
                    }
                    Some("uploadAttachment") => {
                        let done = call["args"]["done"] == true;
                        json!({ "attachment": done.then(|| format!("up_{}", call["args"]["name"].as_str().unwrap_or_default())) })
                    }
                    _ => json!({"sub": 1, "head": self.head}),
                };
                let answer = json!({"id": id, "ok": ok});
                self.side.send(Incoming::Text(answer.to_string()));
                self.calls.push(call);
            }
            cx.run_until_parked();
        }
    }

    pub fn push(&mut self, event: &str, payload: Value, cx: &mut VisualTestContext) {
        // The client knows a subscription from the answer that made it.
        self.answer(cx);
        let push = json!({"event": event, "sub": 1, "payload": payload});
        self.side.send(Incoming::Text(push.to_string()));
        self.answer(cx);
    }

    fn events(&mut self, events: &[Value], cx: &mut VisualTestContext) {
        let from = self.head + 1;
        let stored = |(seq, event): (u64, &Value)| json!({"seq": seq, "at": "2026-12-22T07:00:00Z", "event": event});
        let events: Vec<Value> = (from..).zip(events).map(stored).collect();
        self.head += events.len() as u64;
        self.push("sessionEvents", json!({"session": "a", "events": events}), cx);
    }

    pub fn tells(&mut self, event: Value, cx: &mut VisualTestContext) {
        self.events(&[event], cx);
    }

    pub fn live(&mut self, cx: &mut VisualTestContext) {
        let mut live = json!({"session": "a", "head": self.head, "partials": [], "prompts": [], "turn": null});
        if self.lists {
            live["queue"] = json!([]);
        }
        self.push("sessionLive", live, cx);
    }

    pub fn starts(&mut self, turn: &str, question: &str, cx: &mut VisualTestContext) {
        let events = [
            json!({"kind": "user", "text": question}),
            json!({"kind": "turnStart", "turnId": turn}),
        ];
        self.events(&events, cx);
    }

    pub fn ends(&mut self, turn: &str, answer: &str, status: &str, cx: &mut VisualTestContext) {
        let events = [
            json!({"kind": "text", "id": format!("{turn}:text"), "text": answer, "parent": null}),
            json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": null, "durationMs": 1, "error": null}),
        ];
        self.events(&events, cx);
    }

    pub fn called(&self, name: &str) -> usize {
        self.calls.iter().filter(|call| call["call"] == name).count()
    }
}

fn row() -> Value {
    json!({
        "id": "a", "kind": "chat", "title": "A", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": null}, "org": "org_1", "project": null, "agent": null, "model": null,
        "parent": null, "archived": false, "createdAt": "2026-12-22T06:30:00Z", "updatedAt": "2026-12-22T06:59:00Z",
    })
}

/// The chat as Gateway's own read has it: one text for each message, questions first.
fn stored(texts: &[&str]) -> OpenedChat {
    let message = |(at, text): (usize, &&str)| {
        let role = if at % 2 == 0 { "user" } else { "assistant" };
        json!({"id": format!("m{at}"), "role": role, "content": text, "createdAt": "2026-12-22T07:00:00Z"})
    };
    let messages: Vec<Value> = texts.iter().enumerate().map(message).collect();
    OpenedChat::from_detail("a".into(), &json!({ "messages": messages }))
}

/// Gateway answers the window's last read of the chat.
fn read(workspace: &Entity<Workspace>, probe: &Probe, texts: &[&str], cx: &mut VisualTestContext) {
    let (id, read) = probe.reads().last().expect("a read").clone();
    workspace.update_in(cx, |workspace, window, cx| {
        let chat = Ok(stored(texts));
        let cached = false;
        workspace.handle(Event::ChatRead { read, id, cached, chat }, window, cx);
    });
    cx.run_until_parked();
}

pub(super) fn open(workspace: &Entity<Workspace>, probe: &Probe, texts: &[&str], cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.open(&chat("a"), window, cx));
    read(workspace, probe, texts, cx);
}

/// What the chat shows, and whether an answer runs.
pub(super) fn shown(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<String>, bool) {
    workspace.read_with(cx, |workspace, cx| {
        let entries = workspace.open_chat.entries(cx).iter();
        let texts = entries.map(|entry| match entry.role {
            Role::User => entry.text.to_string(),
            _ => entry.streamed.clone(),
        });
        (texts.collect(), workspace.chat_turns.asking.is_some())
    })
}

#[gpui_kit::test]
fn an_answer_from_elsewhere_streams_into_the_open_chat(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let mut server = Server::start(&probe, cx);
    let (workspace, cx) = fixture(cx, &probe);
    open(&workspace, &probe, &["One", "Two"], cx);
    server.starts("tu_1", "One", cx);
    server.ends("tu_1", "Two", "completed", cx);
    server.live(cx);
    assert_eq!(shown(&workspace, cx), (vec!["One".into(), "Two".into()], false));

    server.starts("tu_2", "From the web", cx);
    let delta = json!({"id": "tu_2:text", "text": "Hel", "offset": 0});
    server.push("sessionDelta", json!({"session": "a", "delta": delta}), cx);
    let (texts, answering) = shown(&workspace, cx);
    assert_eq!((texts[2..].join("|"), answering), ("From the web|Hel".into(), true));

    // What the person writes meanwhile waits, then goes as it does today.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.enqueue_chat("Then this".into(), Default::default(), false, window, cx);
    });
    assert!(probe.asks().is_empty());
    server.ends("tu_2", "Hello.", "completed", cx);
    let (texts, answering) = shown(&workspace, cx);
    assert_eq!(
        (texts[2..].join("|"), answering),
        ("From the web|Hello.|Then this|".into(), true)
    );
    assert_eq!(probe.asks().len(), 1);
}

#[gpui_kit::test]
fn a_followed_answer_ends_with_what_gateway_stored(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let mut server = Server::start(&probe, cx);
    let (workspace, cx) = fixture(cx, &probe);
    // Gateway stored the question before the window read the chat.
    open(&workspace, &probe, &["One"], cx);
    server.starts("tu_1", "One", cx);
    server.live(cx);
    assert_eq!(shown(&workspace, cx), (vec!["One".into(), String::new()], true));
    server.ends("tu_1", "Two", "completed", cx);
    assert_eq!(shown(&workspace, cx), (vec!["One".into(), "Two".into()], false));
    read(&workspace, &probe, &["One", "Two"], cx);
    workspace.read_with(cx, |workspace, cx| {
        let question = &workspace.open_chat.entries(cx)[0];
        assert_eq!(question.stored.id.as_deref(), Some("m0"), "Edit and Rewind need it");
        assert!(workspace.chat_run.at.is_none());
    });
    assert!(probe.asks().is_empty() && probe.stops().is_empty());
}

#[gpui_kit::test]
fn the_windows_own_turn_shows_once(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let mut server = Server::start(&probe, cx);
    let (workspace, cx) = fixture(cx, &probe);
    open(&workspace, &probe, &["One", "Two"], cx);
    server.live(cx);
    let asked = ask(&workspace, cx, &probe, "Mine");
    // Its answer over the REST API can end before the protocol tells that it began.
    super::complete(&probe, &asked, "Done.");
    cx.run_until_parked();
    let reads = probe.reads().len();
    server.starts("tu_1", "Mine", cx);
    server.ends("tu_1", "Done.", "completed", cx);
    let texts = ["One", "Two", "Mine", "Done."].map(String::from).to_vec();
    assert_eq!(shown(&workspace, cx), (texts, false));
    assert_eq!(probe.reads().len(), reads);
}

#[gpui_kit::test]
fn stop_asks_the_server_and_waits_for_its_end(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let mut server = Server::start(&probe, cx);
    let (workspace, cx) = fixture(cx, &probe);
    open(&workspace, &probe, &["One", "Two"], cx);
    server.live(cx);
    server.starts("tu_1", "From the web", cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.stop(window, cx));
    server.answer(cx);
    assert_eq!(server.called("interruptSession"), 1);
    assert!(shown(&workspace, cx).1, "the server ends it");
    server.ends("tu_1", "Half an", "interrupted", cx);
    let (texts, answering) = shown(&workspace, cx);
    assert_eq!((texts[3].as_str(), answering), ("Half an", false));
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.open_chat.entries(cx).last().expect("the answer").stopped);
    });
}

#[gpui_kit::test]
fn a_turn_the_window_could_not_hear_brings_the_chat_again(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let mut server = Server::start(&probe, cx);
    let (workspace, cx) = fixture(cx, &probe);
    open(&workspace, &probe, &["One", "Two"], cx);
    server.live(cx);
    let reads = probe.reads().len();
    let whole = [
        json!({"kind": "user", "text": "Three"}),
        json!({"kind": "turnStart", "turnId": "tu_1"}),
        json!({"kind": "text", "id": "tu_1:text", "text": "Four", "parent": null}),
        json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null, "durationMs": 1, "error": null}),
    ];
    server.events(&whole, cx);
    assert_eq!(probe.reads().len(), reads + 1);
    read(&workspace, &probe, &["One", "Two", "Three", "Four"], cx);
    let texts = ["One", "Two", "Three", "Four"].map(String::from).to_vec();
    assert_eq!(shown(&workspace, cx), (texts, false));
}

#[gpui_kit::test]
fn a_chat_left_stops_its_feed_and_a_gateway_without_the_protocol_has_none(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (workspace, cx) = fixture(cx, &probe);
    open(&workspace, &probe, &["One", "Two"], cx);
    workspace.read_with(cx, |workspace, _| assert!(workspace.chat_run.binding.is_none()));
    let mut server = Server::start(&probe, cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.new_chat(window, cx));
    open(&workspace, &probe, &["One", "Two"], cx);
    server.live(cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.new_chat(window, cx));
    server.answer(cx);
    assert_eq!((server.called("watchSession"), server.called("unwatch")), (1, 1));
}
