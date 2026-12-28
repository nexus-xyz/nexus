//! The Assistant in the browser: its row and its address, an answer that streams, stop, Retry, and an approval. A fake
//! takes the calls and answers when the test says so; `nexus-assistant` tests the rules.

use std::cell::RefCell;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::Modifiers;
use nexus_assistant::pane::{Asks, Call, Chunk, Stream};
use serde_json::Value;

use super::*;
use crate::assistant_place::AssistantOpen;

/// A call, and the way to answer it.
type Asked = (Call, UnboundedSender<Chunk>);

/// What takes the calls: the calls so far.
#[derive(Clone, Default)]
struct Service(Rc<RefCell<Vec<Asked>>>);

impl Asks for Service {
    fn ask(&self, call: Call) -> Stream {
        let (told, chunks) = unbounded();
        self.0.borrow_mut().push((call, told));
        Stream { chunks, _stop: None }
    }
}

impl Service {
    fn calls(&self, wanted: impl Fn(&Call) -> bool) -> usize {
        self.0.borrow().iter().filter(|(call, _)| wanted(call)).count()
    }

    fn send(&self, wanted: impl Fn(&Call) -> bool, chunks: Vec<Chunk>, cx: &mut VisualTestContext) {
        let calls = self.0.borrow();
        let (_, told) = calls.iter().rev().find(|(call, _)| wanted(call)).expect("the call");
        for chunk in chunks {
            told.unbounded_send(chunk).ok();
        }
        drop(calls);
        draw(cx);
    }

    /// The whole answer of a call that does not stream.
    fn answer(&self, wanted: impl Fn(&Call) -> bool, status: u16, body: Value, cx: &mut VisualTestContext) {
        let body = Chunk::Data(body.to_string().into_bytes());
        self.send(wanted, vec![head(status, "application/json"), body, Chunk::End], cx);
    }

    fn asked(&self) -> Vec<Value> {
        let calls = self.0.borrow();
        let bodies = calls.iter().filter_map(|(call, _)| match call {
            Call::Ask { body } => Some(serde_json::from_str(body).expect("JSON")),
            _ => None,
        });
        bodies.collect()
    }
}

fn head(status: u16, kind: &str) -> Chunk {
    Chunk::Head {
        status,
        content_type: kind.into(),
    }
}

fn event(name: &str, data: Value) -> Chunk {
    Chunk::Data(format!("event: {name}\ndata: {data}\n\n").into_bytes())
}

const ASK: fn(&Call) -> bool = |call| matches!(call, Call::Ask { .. });
const READ: fn(&Call) -> bool = |call| matches!(call, Call::Read { .. });
const DECIDE: fn(&Call) -> bool = |call| matches!(call, Call::Decide { .. });

fn serve(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Service {
    let service = Service::default();
    let asks = service.clone();
    app.update(cx, |app, cx| {
        app.assistant = AssistantOpen::served_by(Rc::new(move |org| {
            assert_eq!(org, "acme");
            Rc::new(asks.clone())
        }));
        cx.notify();
    });
    draw(cx);
    service
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn address(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| app.route_path().expect("an address"))
}

fn said(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Vec<String> {
    app.read_with(cx, |app, cx| {
        let page = app.assistant.page().expect("the page").read(cx);
        page.spoken().into_iter().map(|(_, text)| text).collect()
    })
}

/// Opens the Assistant from its row, and asks `question`.
fn ask(question: &str, service: &Service, cx: &mut VisualTestContext) {
    let before = service.calls(ASK);
    cx.simulate_input(question);
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(service.calls(ASK), before + 1, "Enter asks");
}

#[gpui_kit::test]
fn only_a_page_that_serves_the_assistant_has_its_row(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    assert!(!drawn("assistant", cx));
    // Its address opens a new chat there.
    let route = Route {
        agent: Some(None),
        ..Route::default()
    };
    app.update(cx, |app, cx| app.show(route, cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme");
    assert!(drawn("composer-surface", cx));

    serve(&app, cx);
    click("assistant", cx);
    assert_eq!(address(&app, cx), "/acme/agent");
    assert!(drawn("agent-composer", cx) && !drawn("composer-surface", cx));
}

#[gpui_kit::test]
fn an_answer_streams_and_its_conversation_gets_the_address(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let service = serve(&app, cx);
    click("assistant", cx);
    ask("What is new?", &service, cx);
    assert_eq!(service.asked()[0]["message"], "What is new?");
    assert!(drawn("agent-stop", cx) && !drawn("agent-send", cx));

    let pieces = vec![
        head(200, "text/event-stream"),
        event("started", json!({"conversation": "c-1"})),
        event("model", json!({"model": "auto"})),
        event("text", json!({"delta": "Two things."})),
    ];
    service.send(ASK, pieces, cx);
    assert_eq!(address(&app, cx), "/acme/agent?c=c-1");
    assert_eq!(said(&app, cx), ["What is new?"], "the answer is not whole yet");

    // The answer goes on while the person is in a chat.
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    assert!(drawn("composer-surface", cx));
    let reply = json!({"conversation": "c-1", "messages": [{"kind": "answer", "text": "Two things."}]});
    service.send(ASK, vec![event("done", reply), Chunk::End], cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1", "the address is the chat's");
    click("assistant", cx);
    assert_eq!(address(&app, cx), "/acme/agent?c=c-1");
    assert_eq!(said(&app, cx), ["What is new?", "Two things."]);

    // The next question is in the same conversation. A new one starts empty, at its own address.
    ask("And then?", &service, cx);
    assert_eq!(service.asked()[1]["conversation"], "c-1");
    click("agent-stop", cx);
    assert!(drawn("agent-send", cx), "Stop gives Send back");
    click("agent-new", cx);
    assert_eq!(address(&app, cx), "/acme/agent");
    assert!(said(&app, cx).is_empty());
}

#[gpui_kit::test]
fn a_question_that_did_not_go_out_can_be_asked_again(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let service = serve(&app, cx);
    click("assistant", cx);
    ask("Hello", &service, cx);
    let refusal = json!({"error": "rate_limited", "detail": "Too many questions."});
    service.answer(ASK, 429, refusal, cx);
    assert!(app.read_with(cx, |app, cx| {
        app.assistant.page().expect("the page").read(cx).trouble().is_some()
    }));
    click("agent-retry", cx);
    assert_eq!(service.calls(ASK), 2);
    assert_eq!(service.asked()[1]["message"], "Hello");
    assert_eq!(said(&app, cx), ["Hello"], "asked again, not twice in the thread");
}

#[gpui_kit::test]
fn an_address_reads_its_conversation_and_a_write_waits_for_the_person(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let service = serve(&app, cx);
    let route = Route::parse("", "/acme/agent?c=c-7");
    app.update(cx, |app, cx| app.show(route, cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/agent?c=c-7");
    let turns = json!({"turns": [{"role": "user", "text": "Hi"}, {"role": "agent", "text": "Hello."}]});
    service.answer(READ, 200, turns, cx);
    assert_eq!(said(&app, cx), ["Hi", "Hello."]);

    ask("Write to Ana", &service, cx);
    let card = format!("card_{}", "a".repeat(32));
    let write = json!({
        "kind": "pending_action", "card": card, "inChat": "approve-or-decline",
        "detail": "It waits for you.", "approveUrl": "https://nexus.test/approve",
        "write": {
            "summary": "Send the note to Ana", "connector": "slack", "operation": "post_message",
            "effect": "reversible", "arguments": {},
        },
    });
    let reply = json!({"conversation": "c-7", "messages": [write]});
    let whole = vec![head(200, "text/event-stream"), event("done", reply), Chunk::End];
    service.send(ASK, whole, cx);
    assert_eq!(said(&app, cx).last().expect("the write"), "Send the note to Ana");
    // A press right after the card came up approves nothing.
    click("agent-approve", cx);
    assert_eq!(service.calls(DECIDE), 0);
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    click("agent-approve", cx);
    assert_eq!(service.calls(DECIDE), 1);
    let decided =
        service.0.borrow().iter().any(
            |(call, _)| matches!(call, Call::Decide { path, .. } if path == &format!("/agent/writes/{card}/approve")),
        );
    assert!(decided, "the card's own decision");
}

#[gpui_kit::test]
fn a_skill_from_the_menu_goes_with_the_question(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let service = serve(&app, cx);
    click("assistant", cx);
    cx.simulate_input("/we");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(service.calls(ASK), 0, "Enter picks the row, and does not send");
    ask("What do they cost?", &service, cx);
    let asked = service.asked();
    assert_eq!(asked[0]["message"], "What do they cost?");
    assert_eq!(asked[0]["skill"], "web");
    assert_eq!(said(&app, cx), ["/web What do they cost?"]);
}

#[gpui_kit::test]
fn a_watch_nexus_proposes_is_kept_when_the_person_says_so(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let service = serve(&app, cx);
    click("assistant", cx);
    let brief = json!({"brief": {
        "day": "2026-12-23", "at": "2026-12-23T07:58:00.000Z", "head": "Good morning.", "lines": ["Two reviews wait."],
    }});
    service.answer(|call| matches!(call, Call::Brief), 200, brief, cx);
    assert_eq!(said(&app, cx), ["Good morning.", "Two reviews wait."]);

    ask("Tell me when it merges", &service, cx);
    let watch = json!({
        "target": {"kind": "pull", "repo": "acme/web", "number": 12}, "every": false, "said": "Tell me when it merges",
        "cadence": "hourly", "days": 7, "tells": ["push"],
    });
    let notice = json!({
        "kind": "notice", "topic": "watches", "state": "proposed", "text": "I can watch it.", "watch": watch,
    });
    let reply = json!({"conversation": "c-1", "messages": [notice]});
    let whole = vec![head(200, "text/event-stream"), event("done", reply), Chunk::End];
    service.send(ASK, whole, cx);
    let keeps = |call: &Call| matches!(call, Call::KeepWatch { .. });
    assert_eq!(service.calls(keeps), 0, "nothing is kept before Keep");
    click("agent-watch-keep", cx);
    assert_eq!(service.calls(keeps), 1);
}

#[gpui_kit::test]
fn settings_over_the_assistant_lead_back_to_its_conversation(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    let service = serve(&app, cx);
    app.update(cx, |app, cx| app.show(Route::parse("", "/acme/agent?c=c-7"), cx));
    draw(cx);
    let turns = json!({"turns": [{"role": "user", "text": "Hi"}]});
    service.answer(READ, 200, turns, cx);
    app.update(cx, |app, cx| app.open_settings(cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/settings/preferences");
    assert!(!drawn("agent-composer", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/agent?c=c-7");
    assert!(drawn("agent-composer", cx));
    assert_eq!(service.calls(READ), 1, "the conversation kept its place");
}

#[gpui_kit::test]
fn the_inbox_and_the_assistant_take_each_others_place(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    serve(&app, cx);
    app.update(cx, |app, cx| app.open_inbox(cx));
    draw(cx);
    app.update(cx, |app, cx| app.open_assistant(cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/agent");
    assert!(drawn("agent-composer", cx));

    app.update(cx, |app, cx| app.open_inbox(cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/notifications");
    assert!(!drawn("agent-composer", cx), "the Inbox covers the Assistant");
}
