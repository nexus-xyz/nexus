//! Sessions on agents of the person's own, through the calls that every session has: what works, what is refused, and
//! who sees none of them.

use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::lease::Reserve;
use serde_json::{Value, json};

use super::conformance_tests::Host;
use super::custom_agents_tests::{app, approved_agent, ask, peer, profile, project, ready, refused, until, works};
use super::ui_tests::comes;
use crate::server::Peer;

/// The scripts of the peer. This one writes "First second", asks for permission, and ends when it gets an answer.
const ASKS: &str = "partial";
/// This one writes "First " and works until it is killed.
const WORKS_ON: &str = "ignore-cancel";

/// A service with one approved agent, which can go on with a session that ended.
async fn with_an_agent() -> (Host, String) {
    let (mut host, agents) = ready().await;
    let agent = approved_agent(&mut host, &agents, &profile(&peer("load"), &["--stdio"])).await;
    (host, agent)
}

async fn starts(host: &mut Host, agent: &str, text: &str) -> String {
    let start = json!({"agent": agent, "project": project(host), "text": text});
    let started = ask(host, "startCustomAgent", start).await;
    started["ok"]["session"].as_str().expect("a session").to_owned()
}

async fn sends(host: &mut Host, session: &str, text: &str) -> Value {
    let mut sent = ask(host, "sendSessionMessage", json!({"session": session, "text": text})).await;
    assert!(sent["ok"].is_object(), "{sent}");
    sent["ok"].take()
}

/// `getSession`, once `ready` holds for its answer.
async fn session_when(host: &mut Host, session: &str, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..1500 {
        let mut answer = ask(host, "getSession", json!({"session": session})).await;
        assert!(answer["ok"].is_object(), "{answer}");
        if ready(&answer["ok"]) {
            return answer["ok"].take();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("it never came: {what}");
}

/// The id of the one prompt that is open.
async fn prompt(host: &mut Host, session: &str) -> String {
    let open = |now: &Value| now["prompts"].as_array().is_some_and(|prompts| prompts.len() == 1);
    let now = session_when(host, session, "a prompt", open).await;
    now["prompts"][0]["requestId"].as_str().expect("an id").to_owned()
}

async fn answers(host: &mut Host, session: &str, request: &str, decision: &str) -> Value {
    let answer = json!({"session": session, "requestId": request, "decision": decision});
    ask(host, "answerSessionPrompt", answer).await
}

/// The turn once it ended.
async fn ended(host: &mut Host, session: &str, turn: &str) -> Value {
    for _ in 0..50 {
        let wait = json!({"session": session, "turn": turn, "waitMs": 1000});
        let answer = ask(host, "getTurn", wait).await;
        let state = answer["ok"]["state"].as_str().unwrap_or_else(|| panic!("{answer}"));
        if !["queued", "running"].contains(&state) {
            return answer["ok"].clone();
        }
    }
    panic!("the turn never ended");
}

async fn listed(host: &mut Host) -> Vec<Value> {
    let answer = ask(host, "listSessions", json!({})).await;
    answer["ok"]["rows"].as_array().expect("rows").clone()
}

fn at_rest(now: &Value) -> bool {
    now["row"]["busy"] == false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn such_a_session_is_read_and_steered_as_any_other() {
    let (mut host, agent) = with_an_agent().await;
    let session = starts(&mut host, &agent, ASKS).await;
    let first = prompt(&mut host, &session).await;

    let rows = listed(&mut host).await;
    let row = rows.iter().find(|row| row["id"] == session.as_str()).expect("its row");
    assert_eq!(row["customAgent"], json!({"id": agent, "name": "Hermes"}), "{row}");
    assert_eq!((&row["busy"], &row["openPrompts"]), (&json!(true), &json!(1)), "{row}");
    assert!(rows.iter().any(|row| row["id"] == "a"), "beside the others");

    let sent = sends(&mut host, &session, ASKS).await;
    assert_eq!(
        (&sent["queued"], &sent["position"]),
        (&json!(true), &json!(1)),
        "{sent}"
    );
    let now = ask(&mut host, "getSession", json!({"session": session})).await;
    let running = now["ok"]["turn"]["id"].as_str().expect("a turn").to_owned();
    assert_eq!(now["ok"]["row"]["queued"], 1, "{now}");

    refused(
        &answers(&mut host, &session, "no such prompt", "allow").await,
        "prompt_not_open",
    );
    let answer = answers(&mut host, &session, &first, "allow").await;
    assert_eq!(answer["ok"], json!({}), "{answer}");
    let turn = ended(&mut host, &session, &running).await;
    assert_eq!(
        (&turn["state"], &turn["result"]["text"]),
        (&json!("done"), &json!("First second"))
    );
    refused(&answers(&mut host, &session, &first, "allow").await, "prompt_not_open");

    // The message that waited is the next turn, under the id that its send answered.
    prompt(&mut host, &session).await;
    let next = sent["turn"].as_str().expect("a turn");
    let stopped = ask(&mut host, "interruptSession", json!({"session": session})).await;
    assert_eq!(stopped["ok"], json!({}), "{stopped}");
    assert_eq!(ended(&mut host, &session, next).await["state"], "interrupted");

    let page = ask(&mut host, "listSessionEvents", json!({"session": session, "after": 0})).await;
    let events = page["ok"]["events"].as_array().expect("events");
    let typed = events.iter().filter(|event| event["event"]["kind"] == "user");
    assert_eq!(typed.count(), 2, "{page}");
    let seqs: Vec<_> = events
        .iter()
        .map(|event| event["seq"].as_u64().expect("a seq"))
        .collect();
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "no gaps");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_starts_a_stopped_agent_again() {
    let (mut host, agent) = with_an_agent().await;
    let workbench = host.server.api.workbench().clone();
    let session = starts(&mut host, &agent, WORKS_ON).await;
    session_when(&mut host, &session, "the turn", |now| now["turn"]["state"] == "running").await;

    let stopped = ask(&mut host, "stopSession", json!({"session": session})).await;
    assert_eq!(stopped["ok"], json!({}), "{stopped}");
    until("the end of the process", || async {
        (!works(&workbench)).then_some(())
    })
    .await;
    session_when(&mut host, &session, "rest", at_rest).await;
    let nothing = ask(&mut host, "interruptSession", json!({"session": session})).await;
    assert_eq!(nothing["ok"], json!({}), "nothing runs, so nothing to stop: {nothing}");

    let sent = sends(&mut host, &session, ASKS).await;
    assert_eq!(sent["queued"], false, "{sent}");
    let request = prompt(&mut host, &session).await;
    answers(&mut host, &session, &request, "deny").await;
    let turn = ended(&mut host, &session, sent["turn"].as_str().expect("a turn")).await;
    assert_eq!(turn["state"], "done", "{turn}");
}

/// The next push of the watch that `ends` the wait, and every push before it.
async fn pushes(host: &mut Host, what: &str, ends: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut got = Vec::new();
    while !got.last().is_some_and(&ends) {
        assert!(got.len() < 200, "it never came: {what}: {got:?}");
        got.push(comes(host).await);
    }
    got
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watch_gets_the_log_and_then_what_happens() {
    let (mut host, agent) = with_an_agent().await;
    let session = starts(&mut host, &agent, ASKS).await;
    let request = prompt(&mut host, &session).await;

    let watch = json!({"id": 5, "call": "watchSession", "args": {"session": session, "after": 0}});
    host.send(watch).await;
    let caught_up = pushes(&mut host, "the live state", |push| push["event"] == "sessionLive").await;
    assert_eq!(caught_up[0]["id"], 5, "{caught_up:?}");
    let live = &caught_up.last().expect("a push")["payload"];
    assert_eq!(live["prompts"][0]["requestId"], request.as_str(), "{live}");
    assert_eq!(live["turn"]["state"], "running", "{live}");

    let answer = json!({"session": session, "requestId": request, "decision": "allow", "idempotencyKey": "k"});
    host.send(json!({"id": 6, "call": "answerSessionPrompt", "args": answer}))
        .await;
    let ends_turn = |push: &Value| {
        let events = push["payload"]["events"].as_array();
        events.is_some_and(|events| events.iter().any(|event| event["event"]["kind"] == "turnEnd"))
    };
    let after = pushes(&mut host, "the end of the turn", ends_turn).await;
    let head = live["head"].as_u64().expect("a head");
    let events = after.iter().filter_map(|push| push["payload"]["events"].as_array());
    let seqs: Vec<_> = events.flatten().map(|event| event["seq"].clone()).collect();
    let next: Vec<_> = (head + 1..).take(seqs.len()).map(Value::from).collect();
    assert_eq!(seqs, next, "in order, with no gaps");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_app_that_shows_no_reviews_sees_none_of_them() {
    let (mut host, agent) = with_an_agent().await;
    let session = starts(&mut host, &agent, ASKS).await;
    let request = prompt(&mut host, &session).await;
    let given = json!({"session": session});
    for (peer, features) in [(Peer::Local, &[][..]), (Peer::Relayed, &["customAgents"][..])] {
        app(&mut host, peer, features).await;
        let rows = listed(&mut host).await;
        assert!(
            rows.iter().all(|row| row["id"] != session.as_str()),
            "{peer:?}: {rows:?}"
        );
        for call in [
            "getSession",
            "listSessionEvents",
            "interruptSession",
            "stopSession",
            "deleteSession",
        ] {
            refused(&ask(&mut host, call, given.clone()).await, "session_not_found");
        }
        host.send(json!({"id": 1, "call": "watchSession", "args": given})).await;
        refused(&comes(&mut host).await, "session_not_found");
        let more = json!({"session": session, "text": "more"});
        refused(&ask(&mut host, "sendSessionMessage", more).await, "session_not_found");
        refused(
            &answers(&mut host, &session, &request, "allow").await,
            "session_not_found",
        );
    }
    app(&mut host, Peer::Local, &["customAgents"]).await;
    assert_eq!(prompt(&mut host, &session).await, request, "nothing of it was done");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_such_a_session_cannot_do_is_refused_and_does_nothing() {
    let (mut host, agent) = with_an_agent().await;
    let session = starts(&mut host, &agent, ASKS).await;
    prompt(&mut host, &session).await;
    let refusals = [
        ("rewindSession", json!({"session": session, "to": 1})),
        ("configureSession", json!({"session": session, "model": "opus"})),
        (
            "sendSessionMessage",
            json!({"session": session, "text": "more", "webSearch": true}),
        ),
        ("sendSessionMessage", json!({"session": session, "text": " "})),
        ("updateSession", json!({"session": session, "settled": true})),
    ];
    for (call, args) in refusals {
        let answer = ask(&mut host, call, args).await;
        assert_eq!(answer["error"]["code"], "invalid_request", "{call}: {answer}");
    }
    let now = ask(&mut host, "getSession", json!({"session": session})).await;
    assert_eq!(now["ok"]["row"]["queued"], 0, "{now}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_names_files_away_and_deletes_one() {
    let (mut host, agent) = with_an_agent().await;
    let workbench = host.server.api.workbench().clone();
    let session = starts(&mut host, &agent, WORKS_ON).await;
    let change = json!({"session": session, "title": "Try Hermes", "archived": true});
    let changed = ask(&mut host, "updateSession", change).await;
    let row = &changed["ok"]["row"];
    assert_eq!(
        (&row["title"], &row["archived"]),
        (&json!("Try Hermes"), &json!(true)),
        "{changed}"
    );
    let live = ask(&mut host, "listSessions", json!({"archived": false})).await;
    let rows = live["ok"]["rows"].as_array().expect("rows");
    assert!(rows.iter().all(|row| row["id"] != session.as_str()), "{live}");

    let deleted = ask(&mut host, "deleteSession", json!({"session": session})).await;
    assert!(deleted["ok"].is_object(), "{deleted}");
    assert!(!works(&workbench), "its agent ended with it");
    refused(
        &ask(&mut host, "getSession", json!({"session": session})).await,
        "session_not_found",
    );
}

/// They are the person's, so they are in no list while nobody is signed in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_takes_them_from_the_list() {
    let (mut host, agent) = with_an_agent().await;
    let session = starts(&mut host, &agent, ASKS).await;
    prompt(&mut host, &session).await;
    host.server.local.as_ref().expect("the service").sign_out();
    let rows = listed(&mut host).await;
    assert!(rows.iter().all(|row| row["customAgent"].is_null()), "{rows:?}");
}

/// An update ends the service, and the agents in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_waits_for_the_agents_turn_and_then_lets_no_message_in() {
    let (mut host, agent) = with_an_agent().await;
    let workbench = host.server.api.workbench().clone();
    for other in ["a", "b"] {
        host.sessions[other].rests().expect("at rest");
    }
    assert!(!workbench.lease().held_for(Reserve::Update), "no other work");
    let session = starts(&mut host, &agent, WORKS_ON).await;
    let busy = workbench.reserve(Reserve::Update).expect_err("the agent works");
    assert!(busy.to_string().contains("an agent is working"), "{busy}");

    ask(&mut host, "stopSession", json!({"session": session})).await;
    until("the update's turn", || async {
        workbench.reserve(Reserve::Update).ok()
    })
    .await;
    let message = json!({"session": session, "text": ASKS});
    refused(&ask(&mut host, "sendSessionMessage", message).await, "invalid_request");
    let start = json!({"agent": agent, "project": project(&host), "text": ASKS});
    let answer = ask(&mut host, "startCustomAgent", start).await;
    refused(&answer, "custom_agents_unavailable");
    assert!(!works(&workbench), "neither started an agent");
}
