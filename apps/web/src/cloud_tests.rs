//! The app signed in, on the protocol's fake server: its own window, with no screen and no socket.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use nexus_desktop_protocol::GpuiRuntime;
use nexus_protocol::args::QueueChange;
use nexus_protocol::conformance::{Received, Setup, Target as _};
use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair};
use nexus_protocol_client::{Client, Config};
use nexus_protocol_fake::FakeServer;
use nexus_view_models::sidebar::Arrangement;
use serde_json::{Value, json};

use crate::app::{NexusWeb, Phase};
use crate::gateway::{Failure, Session};
use crate::route::Route;

#[path = "assistant_tests.rs"]
mod assistant;
#[path = "skill_tests.rs"]
mod skill;

#[path = "search_tests.rs"]
mod search;

#[path = "image_tests.rs"]
mod image;

#[path = "channels_tests.rs"]
mod channels;

#[path = "inbox_tests.rs"]
mod inbox;

#[path = "model_tests.rs"]
mod model;

#[path = "preferences_tests.rs"]
mod preferences;

#[path = "elsewhere_tests.rs"]
mod elsewhere;

#[path = "usage_tests.rs"]
mod usage;

#[path = "code_tests.rs"]
mod code;

#[path = "start_tests.rs"]
mod start;

#[path = "steer_tests.rs"]
mod steer;

#[path = "settings_tests.rs"]
mod settings;

/// The fake server at the other end of the app's connection.
struct Server {
    fake: FakeServer,
    connections: MemoryServer,
    side: Option<ServerSide>,
    /// What the app sent, in order.
    heard: Vec<Value>,
    /// The server refuses each of these calls, with the error's code.
    refuses: Option<(&'static str, &'static str)>,
    /// What the server answers to `listModels`. None: it is an older one, with no such call.
    models: Option<Value>,
    /// What the server answers to `resolveSessionStart`, from what it was asked. None: what the fake server says.
    starts: Option<fn(&Value) -> Value>,
}

impl Server {
    /// Carries frames both ways until neither side has more to say.
    fn settle(&mut self, cx: &mut VisualTestContext) {
        loop {
            cx.run_until_parked();
            let mut moved = false;
            if let Some(Some(side)) = self.connections.next().now_or_never() {
                self.fake.connect();
                self.side = Some(side);
                moved = true;
            }
            let Some(side) = &mut self.side else { return };
            while let Some(frame) = side.try_receive() {
                moved = true;
                let frame: Value = serde_json::from_str(&frame).expect("JSON");
                self.heard.push(frame.clone());
                match self.refuses {
                    Some((call, code)) if frame["call"] == call => {
                        let error = json!({"type": "api_error", "code": code, "message": "Refused."});
                        side.send(Incoming::Text(json!({"id": frame["id"], "error": error}).to_string()));
                    }
                    // The fake server does not offer these: it only says yes.
                    _ if frame["call"] == "rewindSession" || frame["call"] == "stopSession" => {
                        side.send(Incoming::Text(json!({"id": frame["id"], "ok": {}}).to_string()));
                    }
                    _ if frame["call"] == "listModels" && self.models.is_some() => {
                        side.send(Incoming::Text(
                            json!({"id": frame["id"], "ok": self.models}).to_string(),
                        ));
                    }
                    _ if frame["call"] == "resolveSessionStart" && self.starts.is_some() => {
                        let answer = self.starts.map(|start| start(&frame["args"]));
                        side.send(Incoming::Text(json!({"id": frame["id"], "ok": answer}).to_string()));
                    }
                    _ => self.fake.send(frame),
                }
            }
            while let Received::Frame(frame) = self.fake.receive() {
                side.send(Incoming::Text(frame.to_string()));
                moved = true;
            }
            if !moved {
                return;
            }
        }
    }

    fn emit(&mut self, event: Value, cx: &mut VisualTestContext) {
        self.emit_in("cs_1", event, cx);
    }

    fn emit_in(&mut self, session: &str, event: Value, cx: &mut VisualTestContext) {
        self.fake.emit(&json!({"session": session, "event": event}));
        self.settle(cx);
    }

    /// What the app sent with each `call`.
    fn calls(&self, call: &str) -> Vec<Value> {
        let sent = self.heard.iter().filter(|frame| frame["call"] == call);
        sent.map(|frame| frame["args"].clone()).collect()
    }

    fn stream(&mut self, text: &str, cx: &mut VisualTestContext) {
        self.fake
            .emit_delta(&json!({"session": "cs_1", "delta": {"id": "m_new", "text": text}}));
        self.settle(cx);
    }

    /// The connection drops, and the client's wait before the next one passes.
    fn drop_connection(&mut self, cx: &mut VisualTestContext) {
        let side = self.side.take().expect("a connection");
        side.send(Incoming::Closed(Some(1012)));
        cx.run_until_parked();
    }
}

fn row(id: &str, title: &str, kind: &str, place: &str, hour: u32) -> Value {
    let at = format!("2026-12-21T{hour:02}:00:00Z");
    json!({
        "id": id, "kind": kind, "title": title, "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": place}, "org": "org_1", "project": null, "agent": null, "model": null, "parent": null,
        "archived": false, "createdAt": at, "updatedAt": at,
    })
}

fn setup() -> Setup {
    let said = json!([
        {"kind": "user", "text": "What is new?"},
        {"kind": "turnStart", "turnId": "tu_1"},
        {"kind": "text", "id": "m_1", "text": "Not much.", "parent": null},
        {"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": 0.01, "durationMs": 1, "error": null},
    ]);
    // Used after the answer of `cs_1`, which the fake dates 07:00.
    let mut later = row("cs_2", "Trip to Lisbon", "chat", "cloud", 5);
    later["actedAt"] = "2026-12-21T07:30:00Z".into();
    serde_json::from_value(json!({"sessions": [
        {"row": row("cs_1", "Release plan", "chat", "cloud", 3), "events": said},
        {"row": later},
        {"row": row("cs_3", "On my computer", "chat", "local", 6)},
        {"row": row("cs_4", "Code on my computer", "code", "local", 7)},
    ]}))
    .expect("a setup")
}

fn session() -> Session {
    serde_json::from_value(json!({"token": "t", "tenant": {"name": "Acme", "slug": "acme"}})).expect("a session")
}

/// The app, signed in, at `chat`'s address. `made` counts the chats it asked Gateway to make: each is `cs_2`.
fn signed_in<'a>(
    chat: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, Rc<Cell<u32>>, &'a mut VisualTestContext) {
    signed_in_with(&setup(), chat, cx)
}

fn signed_in_with<'a>(
    setup: &Setup,
    chat: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<NexusWeb>, Server, Rc<Cell<u32>>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::composer::bind_keys(cx);
        crate::code::bind_keys(cx);
        crate::search::bind_keys(cx);
    });
    let mut app = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| NexusWeb::new(window, cx));
        app = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let app = app.expect("the window made the app");
    let (transport, connections) = pair();
    let config = Config::new("test", "1", "t".to_owned());
    let (client, driver) = Client::new(config, transport, GpuiRuntime::new(cx.executor()));
    cx.executor().spawn(driver.run()).detach();
    let mut fake = FakeServer::new();
    fake.setup(setup);
    let mut server = Server {
        fake,
        connections,
        side: None,
        heard: Vec::new(),
        refuses: None,
        models: None,
        starts: None,
    };
    let made = Rc::new(Cell::new(0));
    let count = Rc::clone(&made);
    let route = Route {
        org: Some("acme".into()),
        chat: chat.map(str::to_owned),
        ..Route::default()
    };
    app.update(cx, |app, cx| {
        let cloud = app.cloud.clone();
        cloud.update(cx, |cloud, cx| {
            let make = move |_| {
                count.set(count.get() + 1);
                futures::future::ready(Ok("cs_2".to_owned())).boxed_local()
            };
            cloud.connect(client, Rc::new(make), cx);
        });
        app.asked(Ok(session()), &route, cx);
    });
    server.settle(cx);
    draw(cx);
    (app, server, made, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn shown(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, _| {
        let open = app.open();
        let messages = open.messages.iter().map(|line| line.text.to_string());
        messages
            .chain(open.streaming.iter().map(|text| format!("… {text}")))
            .collect()
    })
}

fn listed(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, cx| {
        crate::chats::listed(&app.whole(cx))
            .map(|row| row.title.clone())
            .collect()
    })
}

fn error(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| app.error.as_ref().map(|error| error.to_string()))
}

fn draft(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    draw(cx);
    app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string())
}

fn end(turn: &str, status: &str, error: Option<&str>) -> Value {
    json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": null, "durationMs": 1, "error": error})
}

#[gpui_kit::test]
fn the_list_has_the_cloud_chats_and_follows_them(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    assert_eq!(
        listed(&app, cx),
        ["Trip to Lisbon", "Release plan"],
        "the last used first"
    );
    assert_eq!(shown(&app, cx), ["What is new?", "Not much."]);
    // Another app writes in the older chat, and its answer ends.
    server.fake.advance(3_600_000);
    server.emit(json!({"kind": "user", "text": "From my phone"}), cx);
    server.emit(json!({"kind": "turnStart", "turnId": "tu_2"}), cx);
    server.emit(end("tu_2", "completed", None), cx);
    assert_eq!(listed(&app, cx), ["Release plan", "Trip to Lisbon"]);
    assert_eq!(shown(&app, cx), ["What is new?", "Not much.", "From my phone"]);
}

#[gpui_kit::test]
fn an_answer_goes_on_while_another_chat_is_open(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    cx.simulate_input("Tell me more");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(shown(&app, cx), ["What is new?", "Not much.", "Tell me more", "… "]);
    assert_eq!(draft(&app, cx), "");
    app.update(cx, |app, cx| app.open_chat("cs_2".into(), cx));
    server.settle(cx);
    // Paragraph by paragraph, as Desktop shows an answer: the second one is not whole yet.
    server.stream("First.\n\nSecond, not yet", cx);
    assert_eq!(shown(&app, cx), Vec::<String>::new());
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    let text = shown(&app, cx).pop().expect("the answer streams");
    assert!(text.starts_with("… First."), "{text}");
    assert!(!text.contains("Second"), "{text}");
    server.emit(
        json!({"kind": "text", "id": "m_new", "text": "First.\n\nSecond.", "parent": null}),
        cx,
    );
    server.emit(end("tu_100", "completed", None), cx);
    assert_eq!(shown(&app, cx)[3..], ["First.\n\nSecond.".to_owned()]);
}

#[gpui_kit::test]
fn a_dropped_connection_is_said_and_the_chat_catches_up(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    server.drop_connection(cx);
    assert_eq!(error(&app, cx), None, "a short drop goes unsaid");
    server
        .fake
        .emit(&json!({"session": "cs_1", "event": {"kind": "user", "text": "While you were away"}}));
    cx.executor().advance_clock(Duration::from_millis(1600));
    draw(cx);
    assert!(error(&app, cx).is_some_and(|text| text.starts_with("Couldn't reach Nexus")));
    cx.executor().advance_clock(Duration::from_secs(30));
    server.settle(cx);
    assert_eq!(error(&app, cx), None);
    assert_eq!(shown(&app, cx).last().map(String::as_str), Some("While you were away"));
}

#[gpui_kit::test]
fn a_new_chat_searches_the_web_when_its_organization_allows_it(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(None, cx);
    app.update(cx, |app, cx| {
        app.cloud.update(cx, |cloud, _| cloud.set_web_search(true));
    });
    cx.simulate_input("What is new?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    // A chat that was there keeps its own setting.
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    cx.simulate_input("And here?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    let sent = server.calls("sendSessionMessage");
    let search: Vec<(&Value, &Value)> = sent.iter().map(|args| (&args["session"], &args["webSearch"])).collect();
    assert_eq!(search, [(&json!("cs_2"), &json!(true)), (&json!("cs_1"), &Value::Null)]);
}

#[gpui_kit::test]
fn a_new_chat_is_made_once_and_gets_its_first_message(cx: &mut TestAppContext) {
    let (app, mut server, made, cx) = signed_in(None, cx);
    cx.simulate_input("Where to eat?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(made.get(), 1);
    assert_eq!(
        app.read_with(cx, |app, _| app.open().id.clone()).as_deref(),
        Some("cs_2")
    );
    assert_eq!(shown(&app, cx), ["Where to eat?", "… "]);
    assert_eq!(app.read_with(cx, |app, _| app.open().title.clone()), "Trip to Lisbon");
}

#[gpui_kit::test]
fn an_answer_that_failed_says_why_and_try_again_asks_it_again(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    cx.simulate_input("Tell me more");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    server.emit(end("tu_100", "error", Some("The model is busy")), cx);
    assert_eq!(error(&app, cx).as_deref(), Some("The model is busy."));
    app.update(cx, |app, cx| app.try_again(cx));
    server.settle(cx);
    assert_eq!(error(&app, cx), None);
    assert_eq!(shown(&app, cx)[2..], ["Tell me more", "Tell me more", "… "]);
}

#[gpui_kit::test]
fn a_message_that_did_not_go_out_comes_back_when_the_sign_in_ends(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    server.drop_connection(cx);
    cx.simulate_input("Do not lose this");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(shown(&app, cx)[2], "Do not lose this", "it waits for the connection");
    app.update(cx, |app, cx| app.asked(Err(Failure::SignedOut), &Route::default(), cx));
    cx.run_until_parked();
    app.read_with(cx, |app, cx| {
        assert_eq!(*app.phase(), Phase::SignedOut);
        assert_eq!(app.to_keep(cx).texts["cs_1"], "Do not lose this", "once");
    });
}

/// The sign-in ends, and the person looks at the sample chats in the same page.
fn sample_after_sign_out(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| app.asked(Err(Failure::SignedOut), &Route::default(), cx));
    draw(cx);
    app.update(cx, |app, cx| app.start_preview(cx));
    draw(cx);
}

#[gpui_kit::test]
fn a_list_that_comes_after_the_sign_in_ended_does_not_show(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    sample_after_sign_out(&app, cx);
    let samples = listed(&app, cx);
    server.emit(json!({"kind": "user", "text": "Late"}), cx);
    draw(cx);
    assert_eq!(listed(&app, cx), samples);
    assert!(
        samples
            .iter()
            .all(|title| title != "Release plan" && title != "Trip to Lisbon")
    );
}

#[gpui_kit::test]
fn the_sample_chats_start_without_the_text_of_the_session_before(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    cx.simulate_input("private words");
    sample_after_sign_out(&app, cx);
    assert_eq!(draft(&app, cx), "");
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    assert_eq!(draft(&app, cx), "", "undo does not bring it back");
}

#[gpui_kit::test]
fn a_sign_in_that_answers_late_does_not_enter_the_sample_chats(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    sample_after_sign_out(&app, cx);
    let samples = listed(&app, cx);
    app.update(cx, |app, cx| app.asked(Ok(session()), &Route::default(), cx));
    draw(cx);
    assert_eq!(listed(&app, cx), samples);
    app.read_with(cx, |app, _| {
        assert!(app.session().is_none(), "nobody is signed in here")
    });
}

#[gpui_kit::test]
fn the_sample_chats_do_not_offer_the_accounts_of_the_session_before(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    app.update(cx, |app, _| {
        app.read_orgs = Some(Rc::new(|| {
            futures::future::ready(Ok(json!({"orgs": []}))).boxed_local()
        }));
    });
    sample_after_sign_out(&app, cx);
    app.read_with(cx, |app, _| {
        assert!(app.read_orgs.is_none());
        assert!(app.org.is_none(), "sample text is not kept as the organization's");
    });
}

#[gpui_kit::test]
fn a_server_error_at_sign_in_keeps_the_window(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    server.drop_connection(cx);
    let down = Failure::Other("Gateway is down".into());
    app.update(cx, |app, cx| app.asked(Err(down), &Route::default(), cx));
    cx.executor().advance_clock(Duration::from_millis(1600));
    draw(cx);
    assert_eq!(error(&app, cx).as_deref(), Some("Gateway is down. Trying again."));
    app.read_with(cx, |app, _| assert_eq!(*app.phase(), Phase::Ready));
}

#[gpui_kit::test]
fn a_chat_that_is_not_there_has_its_page_and_one_on_its_way_shows_grey_lines(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(None, cx);
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    assert!(cx.debug_bounds("greeting").is_none());
    assert!(cx.debug_bounds("loading").is_some());
    server.settle(cx);
    app.update(cx, |app, cx| app.open_chat("cs_gone".into(), cx));
    server.settle(cx);
    app.read_with(cx, |app, _| assert!(app.open().missing));
}

#[gpui_kit::test]
fn a_chat_is_renamed_archived_restored_and_deleted(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    let archived = |app: &Entity<NexusWeb>, cx: &mut VisualTestContext| {
        app.read_with(cx, |app, cx| {
            app.arranged(&Arrangement::default(), cx)
                .archived
                .iter()
                .map(|row| row.title.clone())
                .collect::<Vec<_>>()
        })
    };
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.rename("cs_1".into(), "Release plan".into(), window, cx);
        });
    });
    draw(cx);
    cx.simulate_input(" for May");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(listed(&app, cx), ["Trip to Lisbon", "Release plan for May"]);
    let cloud = app.read_with(cx, |app, _| app.cloud.clone());
    cloud.update(cx, |cloud, cx| cloud.archive("cs_2", true, cx));
    server.settle(cx);
    assert_eq!(listed(&app, cx), ["Release plan for May"]);
    assert_eq!(archived(&app, cx), ["Trip to Lisbon"]);
    cloud.update(cx, |cloud, cx| cloud.archive("cs_2", false, cx));
    server.settle(cx);
    assert_eq!(archived(&app, cx), Vec::<String>::new());
    // The open chat goes, and a new one takes its place.
    app.update(cx, |app, cx| app.delete_chat("cs_1", cx));
    server.settle(cx);
    assert_eq!(listed(&app, cx), ["Trip to Lisbon"]);
    app.read_with(cx, |app, _| {
        assert_eq!((&app.open().id, app.open().missing), (&None, false))
    });
}

fn waiting(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, _| {
        app.open()
            .waiting
            .iter()
            .map(|message| message.text.to_string())
            .collect()
    })
}

/// Asks "First" in `cs_1`, whose answer starts, then sends "Second" and "Third".
fn two_wait(cx: &mut TestAppContext) -> (Entity<NexusWeb>, Server, &mut VisualTestContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    for text in ["First", "Second", "Third"] {
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
        server.settle(cx);
        draw(cx);
    }
    (app, server, cx)
}

#[gpui_kit::test]
fn messages_sent_while_an_answer_streams_wait_and_go_in_order(cx: &mut TestAppContext) {
    let (app, mut server, cx) = two_wait(cx);
    assert_eq!(waiting(&app, cx), ["Second", "Third"]);
    assert_eq!(shown(&app, cx)[2..], ["First", "… "]);
    server.emit(end("tu_100", "completed", None), cx);
    assert_eq!(waiting(&app, cx), ["Third"]);
    assert_eq!(shown(&app, cx)[2..], ["First", "Second", "… "]);
}

#[gpui_kit::test]
fn escape_stops_the_answer_and_what_waits_waits_for_resume(cx: &mut TestAppContext) {
    let (app, mut server, cx) = two_wait(cx);
    server.stream("As far as it got", cx);
    cx.simulate_keystrokes("escape");
    server.settle(cx);
    assert_eq!(shown(&app, cx)[2..], ["First", "As far as it got"]);
    assert_eq!(error(&app, cx), None, "a stopped answer is no failure");
    app.read_with(cx, |app, _| {
        assert!(!app.open().stoppable);
        assert!(app.open().waiting.iter().all(|message| message.held));
    });
    assert_eq!(waiting(&app, cx), ["Second", "Third"]);
    // Resume lets them go in order, one answer after the other.
    app.update(cx, |app, cx| app.chat().update(cx, |chat, cx| chat.resume_waiting(cx)));
    server.settle(cx);
    assert_eq!(shown(&app, cx)[2..], ["First", "As far as it got", "Second", "… "]);
    app.read_with(cx, |app, _| {
        assert!(app.open().waiting.iter().all(|message| !message.held));
    });
    assert_eq!(waiting(&app, cx), ["Third"]);
}

#[gpui_kit::test]
fn a_waiting_message_is_taken_back_or_sent_now(cx: &mut TestAppContext) {
    let (app, mut server, cx) = two_wait(cx);
    let change = |at: usize, what: QueueChange, cx: &mut VisualTestContext| {
        app.update(cx, |app, cx| {
            let key = app.open().waiting[at].key.clone();
            app.chat().update(cx, |chat, cx| chat.change_waiting(&key, what, cx));
        });
    };
    change(1, QueueChange::SendNow, cx);
    server.settle(cx);
    assert_eq!(shown(&app, cx)[2..], ["First", "Third", "… "]);
    assert_eq!(waiting(&app, cx), ["Second"]);
    change(0, QueueChange::Cancel, cx);
    server.settle(cx);
    assert_eq!(waiting(&app, cx), Vec::<String>::new());
    server.emit(end("tu_102", "completed", None), cx);
    assert_eq!(shown(&app, cx)[2..], ["First", "Third"]);
}

#[gpui_kit::test]
fn what_waits_has_its_words_again_after_a_reload(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(None, cx);
    server.emit(json!({"kind": "turnStart", "turnId": "tu_9"}), cx);
    // Sent by a page that is gone: this one never had the words. Their answers name calls it did not make.
    for (id, text) in [(9001, "Second"), (9002, "Third")] {
        let args = json!({"session": "cs_1", "text": text, "idempotencyKey": text});
        server
            .fake
            .send(json!({"id": id, "call": "sendSessionMessage", "args": args}));
    }
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    server.settle(cx);
    assert_eq!(waiting(&app, cx), ["Second", "Third"]);
    app.update(cx, |app, cx| {
        let key = app.open().waiting[0].key.clone();
        app.chat()
            .update(cx, |chat, cx| chat.change_waiting(&key, QueueChange::Cancel, cx));
    });
    server.settle(cx);
    assert_eq!(waiting(&app, cx), ["Third"]);
    server.emit(end("tu_9", "completed", None), cx);
    assert_eq!(waiting(&app, cx), Vec::<String>::new());
    assert_eq!(shown(&app, cx)[2..], ["Third", "… "]);
}
