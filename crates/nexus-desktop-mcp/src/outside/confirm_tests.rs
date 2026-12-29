use super::super::caller::Caller;
use super::super::grants::{Grants, Scope};
use super::super::tests::{Answering, Fake, quick};
use super::super::{SUSPENDED, tools};
use super::*;
use serde_json::json;
use std::sync::Arc;

fn granted() -> (Arc<Outside>, String) {
    let mut grants = Grants::default();
    let token = grants.add("nexus CLI", Scope::Act).expect("granted");
    (Arc::new(quick(grants)), token)
}

fn call(token: &str, name: &str, arguments: Value) -> Value {
    json!({"token": token, "message": {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": arguments}}})
}

fn code(reply: &Value) -> &Value {
    &reply["result"]["structuredContent"]["error"]["code"]
}

fn start(token: &str) -> Value {
    call(
        token,
        tools::START,
        json!({"project": "nexus", "prompt": "fix the build"}),
    )
}

fn open() -> bool {
    true
}

fn closed() -> bool {
    false
}

fn peer(open: &'static dyn Fn() -> bool) -> Peer<'static> {
    Peer {
        process: Some("/usr/local/bin/nexus (pid 4242)".into()),
        program: Some("/usr/local/bin/nexus".into()),
        open,
    }
}

/// A caller outside every session may be an agent that left its session's process tree, so a start runs only when the
/// person allows it. The prompt's title is the app's words; the client's name and arguments, and the process at the
/// other end, show as data. A denial runs nothing.
#[test]
fn a_start_runs_only_when_the_person_allows_it_and_the_prompt_keeps_client_text_as_data() {
    let (outside, token) = granted();
    let denying = Answering::new(&outside, false);
    let reply = outside.handle_on(&denying, &start(&token), &Caller::person(), &peer(&open));
    assert_eq!(code(&reply), NOT_CONFIRMED);
    assert!(denying.calls.lock().expect("lock").is_empty());
    let asked = denying.asked.lock().expect("lock").clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].client, "nexus CLI");
    assert_eq!(asked[0].action.as_deref(), Some("start a session"));
    assert_eq!(asked[0].details, ["Project: “nexus”", "Prompt: “fix the build”"]);
    assert_eq!(asked[0].process.as_deref(), Some("/usr/local/bin/nexus (pid 4242)"));

    let allowing = Answering::new(&outside, true);
    let reply = outside.handle_on(&allowing, &start(&token), &Caller::person(), &peer(&open));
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

/// A schedule's run (the schedules tools' `run_schedule`) is confirmed like a start, needs a grant that may act, and
/// is refused to a session's process.
#[test]
fn a_schedule_run_is_confirmed_like_a_start() {
    let none = Map::new();
    assert!(high_impact(RUN_SCHEDULE, &none));
    assert!(tools::person_acts(RUN_SCHEDULE, &none));
    let mut grants = Grants::default();
    let read = grants.add("reader", Scope::Read).expect("granted");
    let act = grants.add("nexus CLI", Scope::Act).expect("granted");
    let outside = Arc::new(quick(grants));
    let host = Answering::new(&outside, true);
    let run = |token: &str| call(token, RUN_SCHEDULE, json!({"schedule_id": "s_1"}));
    let reply = outside.handle_from(&host, &run(&read), &Caller::person());
    assert_eq!(reply["result"]["isError"], true);
    assert!(host.asked.lock().expect("lock").is_empty());
    let reply = outside.handle_from(&host, &run(&act), &Caller::person());
    assert_eq!(reply["result"]["isError"], false);
    let asked = host.asked.lock().expect("lock").clone();
    assert_eq!(asked[0].action.as_deref(), Some("run a schedule now"));
    assert_eq!(asked[0].details, ["Schedule: “s_1”"]);
}

/// A confirmation nobody answers denies, and its prompt goes away. While one waits, the same client's next call is
/// refused as busy rather than stacking prompts; another client's still shows.
#[test]
fn an_unanswered_confirmation_denies_and_each_client_waits_its_turn() {
    let mut quiet = quick(Grants::default());
    let quiet_token = quiet.grants().add("nexus CLI", Scope::Act).expect("granted");
    quiet.confirm_wait = Duration::from_millis(20);
    let fake = Fake::default();
    let stop = |token: &str| call(token, tools::STOP, json!({"session_id": "t_a"}));
    let reply = quiet.handle_from(&fake, &stop(&quiet_token), &Caller::person());
    assert_eq!(code(&reply), NOT_CONFIRMED);
    assert!(quiet.pending().is_empty());
    assert!(fake.calls.lock().expect("lock").is_empty());

    let mut grants = Grants::default();
    let first = grants.add("nexus CLI", Scope::Act).expect("granted");
    let other = grants.add("a script", Scope::Act).expect("granted");
    let outside = Arc::new(quick(grants));
    let fake = Arc::new(Fake::default());
    let waiting: Vec<_> = [first.clone(), other]
        .into_iter()
        .map(|token| {
            let (o, f, request) = (outside.clone(), fake.clone(), stop(&token));
            std::thread::spawn(move || o.handle_from(&*f, &request, &Caller::person()))
        })
        .collect();
    let shown = fake.wait_for_prompts(2);
    let busy = outside.handle_from(&*fake, &stop(&first), &Caller::person());
    assert_eq!(code(&busy), BUSY);
    for prompt in &shown {
        assert!(outside.answer(&prompt.id, Some(Scope::Act)));
    }
    for thread in waiting {
        assert_eq!(thread.join().expect("join")["result"]["isError"], false);
    }
    assert_eq!(*fake.calls.lock().expect("lock"), [tools::STOP, tools::STOP]);
}

/// After a denial the client must wait before it asks again, and it is not shown a prompt meanwhile. Three denials in
/// a row suspend its grant: its token reaches nothing, and it cannot ask for a new grant, until the person resumes it.
#[test]
fn denials_back_off_then_suspend_the_grant_until_the_person_resumes_it() {
    let (outside, token) = granted();
    let denying = Answering::new(&outside, false);
    let mut waiting = Outside::new(Grants::default());
    let waiting_token = waiting.grants().add("nexus CLI", Scope::Act).expect("granted");
    waiting.prompts.backoff = Duration::from_secs(60);
    let reply = waiting.handle_from(&denying_for(&waiting), &start(&waiting_token), &Caller::person());
    assert_eq!(code(&reply), NOT_CONFIRMED);
    let again = Fake::default();
    let reply = waiting.handle_from(&again, &start(&waiting_token), &Caller::person());
    assert_eq!(code(&reply), BACKED_OFF);
    assert!(again.asked.lock().expect("lock").is_empty());

    for _ in 0..SUSPEND_AFTER {
        let reply = outside.handle_from(&denying, &start(&token), &Caller::person());
        assert_eq!(code(&reply), NOT_CONFIRMED);
    }
    assert!(outside.grants().views()[0].suspended);
    let reply = outside.handle_from(&denying, &start(&token), &Caller::person());
    assert_eq!(reply["error"]["code"], SUSPENDED);
    let reply = outside.handle_from(&denying, &call(&token, tools::LIST, json!({})), &Caller::person());
    assert_eq!(reply["error"]["code"], SUSPENDED);
    let reconnect = outside.handle(&denying, &json!({"client": "nexus CLI", "connect": "act"}));
    assert_eq!(reconnect["error"]["code"], "suspended");
    assert_eq!(denying.asked.lock().expect("lock").len(), SUSPEND_AFTER as usize);

    let id = outside.grants().views()[0].id.clone();
    assert_eq!(outside.resume(&id), Ok(true));
    let allowing = Answering::new(&outside, true);
    let reply = outside.handle_from(&allowing, &start(&token), &Caller::person());
    assert_eq!(reply["result"]["isError"], false);
}

/// A host whose person denies every prompt of `outside` at once.
fn denying_for(outside: &Outside) -> impl Host + '_ {
    struct Denies<'a>(&'a Outside);
    impl Host for Denies<'_> {
        fn ask(&self, request: &ConsentRequest) {
            self.0.answer(&request.id, None);
        }
        fn call(&self, _: &str, _: &Map<String, Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    Denies(outside)
}

/// A client that closed its connection while the prompt showed gets nothing run, even when the person allows it.
#[test]
fn an_allowed_call_does_not_run_for_a_client_that_left() {
    let (outside, token) = granted();
    let host = Answering::new(&outside, true);
    let reply = outside.handle_on(&host, &start(&token), &Caller::person(), &peer(&closed));
    assert_eq!(code(&reply), CLOSED);
    assert_eq!(host.asked.lock().expect("lock").len(), 1);
    assert!(host.calls.lock().expect("lock").is_empty());
}

/// What a client sent shows on one line, without control characters, and cut.
#[test]
fn the_prompt_shows_the_clients_text_on_one_line_and_cut() {
    let args = |value: Value| value.as_object().cloned().unwrap_or_default();
    let long = "a".repeat(MAX_SHOWN + 10);
    let shown = details(
        tools::SEND,
        &args(json!({"session_id": "t_a\u{1b}[2J", "text": format!("line one\n\nline two {long}")})),
    );
    assert_eq!(shown[0], "Session: “t_a [2J”");
    assert!(shown[1].starts_with("Message: “line one line two a"), "{}", shown[1]);
    assert!(shown[1].ends_with("a…”"), "{}", shown[1]);
    assert!(!shown.concat().chars().any(char::is_control));
}
