use super::super::caller::Caller;
use super::super::grants::{Grants, Scope};
use super::super::tests::{Answering, Fake};
use super::super::tools;
use super::*;
use serde_json::json;
use std::sync::Arc;

fn granted() -> (Arc<Outside>, String) {
    let mut grants = Grants::default();
    let token = grants.add("nexus CLI", Scope::Act).expect("granted");
    (Arc::new(Outside::new(grants)), token)
}

fn call(token: &str, name: &str, arguments: Value) -> Value {
    json!({"token": token, "message": {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": arguments}}})
}

fn code(reply: &Value) -> &Value {
    &reply["result"]["structuredContent"]["error"]["code"]
}

/// A caller outside every session may be an agent that left its session's process tree, so a start runs only when the
/// person allows it. The prompt names the client and what it asks to do; a denial runs nothing.
#[test]
fn a_start_runs_only_when_the_person_allows_it() {
    let (outside, token) = granted();
    let start = call(
        &token,
        tools::START,
        json!({"project": "nexus", "prompt": "fix the build"}),
    );
    let denying = Answering::new(&outside, false);
    let reply = outside.handle_from(&denying, &start, &Caller::person());
    assert_eq!(code(&reply), NOT_CONFIRMED);
    assert!(denying.calls.lock().expect("lock").is_empty());
    let asked = denying.asked.lock().expect("lock").clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].client, "nexus CLI");
    assert_eq!(
        asked[0].action.as_deref(),
        Some("start a session in nexus: “fix the build”")
    );

    let allowing = Answering::new(&outside, true);
    let reply = outside.handle_from(&allowing, &start, &Caller::person());
    assert_eq!(reply["result"]["isError"], false);
    assert_eq!(*allowing.calls.lock().expect("lock"), [tools::START]);
    assert!(outside.pending().is_empty());
}

/// Reading, a session's own message and a reversible change (it shows an Undo notice) ask nothing.
#[test]
fn reads_a_sessions_own_message_and_reversible_changes_ask_nothing() {
    let (outside, token) = granted();
    let host = Answering::new(&outside, false);
    for request in [
        call(&token, tools::LIST, json!({})),
        call(&token, tools::SHOW, json!({"session_id": "t_a"})),
        call(
            &token,
            tools::SEND,
            json!({"session_id": "t_b", "text": "hi", "as_session": {"session_id": "t_a", "token": "s"}}),
        ),
        call(&token, tools::NAME, json!({"session_id": "t_a", "name": "lead"})),
        call(&token, tools::DO, json!({"id": "session.archive"})),
    ] {
        let reply = outside.handle_from(&host, &request, &Caller::person());
        assert_eq!(reply["result"]["isError"], false, "{request}");
    }
    assert!(host.asked.lock().expect("lock").is_empty());
    assert_eq!(host.calls.lock().expect("lock").len(), 5);
}

/// A confirmation nobody answers denies, and its prompt goes away. While one waits, the same client's next call is
/// refused as busy rather than stacking prompts.
#[test]
fn an_unanswered_confirmation_denies_and_a_second_waits_its_turn() {
    let (outside, token) = granted();
    let mut quick = Outside::new(Grants::default());
    let quick_token = quick.grants().add("nexus CLI", Scope::Act).expect("granted");
    quick.confirm_wait = Duration::from_millis(20);
    let fake = Fake::default();
    let stop = |token: &str| call(token, tools::STOP, json!({"session_id": "t_a"}));
    let reply = quick.handle_from(&fake, &stop(&quick_token), &Caller::person());
    assert_eq!(code(&reply), NOT_CONFIRMED);
    assert!(quick.pending().is_empty());
    assert!(fake.calls.lock().expect("lock").is_empty());

    let fake = Arc::new(Fake::default());
    let (o, f, first) = (outside.clone(), fake.clone(), stop(&token));
    let waiting = std::thread::spawn(move || o.handle_from(&*f, &first, &Caller::person()));
    let shown = fake.wait_for_prompts(1);
    let busy = outside.handle_from(&*fake, &stop(&token), &Caller::person());
    assert_eq!(code(&busy), BUSY);
    assert!(outside.answer(&shown[0].id, Some(Scope::Act)));
    assert_eq!(waiting.join().expect("join")["result"]["isError"], false);
    assert_eq!(*fake.calls.lock().expect("lock"), [tools::STOP]);
}

/// What a client sent shows on one line, without control characters, and cut.
#[test]
fn the_prompt_shows_the_clients_text_on_one_line_and_cut() {
    let args = |value: Value| value.as_object().cloned().unwrap_or_default();
    let long = "a".repeat(MAX_SHOWN + 10);
    let shown = describe(
        tools::SEND,
        &args(json!({"session_id": "t_a\u{1b}[2J", "text": format!("line one\n\nline two {long}")})),
    );
    assert!(
        shown.starts_with("message session t_a [2J as you: “line one line two a"),
        "{shown}"
    );
    assert!(shown.ends_with("a…”"), "{shown}");
    assert!(!shown.chars().any(char::is_control));
}
