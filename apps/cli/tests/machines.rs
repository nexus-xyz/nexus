//! `nexus machines` against a stand-in Gateway: the list, one machine, sleep and wake, and deleting machines by id or in
//! bulk. `old` stands in for a Gateway from before `sessionState`, `sessionArchivedAt` and `restorableUntil`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};

fn machine(id: &str, extra: Value) -> Value {
    let mut machine = json!({
        "id": id, "sessionId": "th_1", "title": "Fix the sidebar flicker", "name": "Fix the sidebar flicker",
        "provider": "boat", "size": "default", "state": "ready", "error": null,
        "createdAt": "2026-11-13T00:00:00.000Z", "sleepingSince": null, "stopReason": null, "queuedUntil": null,
        "hostOnline": true, "sessionState": "live", "sessionArchivedAt": null, "restorableUntil": null,
    });
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        machine[key] = value;
    }
    machine
}

fn asleep() -> Value {
    json!({
        "state": "sleeping", "sleepingSince": "2026-11-13T01:00:00.000Z", "stopReason": "idle", "hostOnline": false,
        "restorableUntil": "2099-01-01T00:00:00.000Z",
    })
}

fn with(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        base[key] = value;
    }
    base
}

/// cm_1 runs a live session; cm_2 sleeps, its session archived; cm_3 sleeps, its session deleted; cm_4 is a bot's and
/// has no session; cm_5 has no session and was made just now.
fn machines() -> Vec<Value> {
    let archived = json!({ "title": null, "name": "Cloud", "sessionState": "archived", "sessionArchivedAt": "2026-11-14T00:00:00.000Z" });
    vec![
        machine("cm_1", json!({})),
        machine("cm_2", with(asleep(), archived)),
        machine("cm_3", with(asleep(), json!({ "sessionState": "deleted" }))),
        machine("cm_4", json!({ "sessionState": "none", "managedBy": "bot_1" })),
        machine(
            "cm_5",
            json!({ "sessionState": "none", "createdAt": "2999-01-01T00:00:00.000Z" }),
        ),
    ]
}

/// A machine as a Gateway from before the session fields sends it.
fn without_session_fields(mut machine: Value) -> Value {
    for key in ["sessionState", "sessionArchivedAt", "restorableUntil"] {
        machine.as_object_mut().expect("machine").remove(key);
    }
    machine
}

fn route(method: &str, path: &str, old: bool) -> Response {
    let listed = |machines: Vec<Value>| {
        let machines: Vec<Value> = if old {
            machines.into_iter().map(without_session_fields).collect()
        } else {
            machines
        };
        answer(200, json!({ "machines": machines }))
    };
    let stopping =
        json!({ "error": { "message": "This machine is still going to sleep", "code": "cloud_machine_stopping" } });
    match (method, path) {
        ("GET", "/v1/cloud/machines") => listed(machines()),
        ("GET", "/v1/cloud/machines/cm_2") => answer(200, machines()[1].clone()),
        ("POST", "/v1/cloud/machines/cm_1/sleep") => answer(200, machine("cm_1", asleep())),
        ("POST", "/v1/cloud/machines/cm_2/wake") => answer(200, machine("cm_2", json!({ "state": "starting" }))),
        ("POST", "/v1/cloud/machines/cm_6/wake") => answer(503, stopping),
        ("POST", "/v1/cloud/machines/cm_7/wake") => answer(200, machine("cm_7", json!({ "state": "gone" }))),
        (
            "DELETE",
            "/v1/cloud/machines/cm_1"
            | "/v1/cloud/machines/cm_2"
            | "/v1/cloud/machines/cm_3"
            | "/v1/cloud/machines/cm_5",
        ) => StatusCode::NO_CONTENT.into_response(),
        ("DELETE", "/v1/cloud/machines/cm_8") => answer(
            403,
            json!({ "error": { "message": "Not your machine", "code": "forbidden" } }),
        ),
        _ => answer(404, json!({ "error": { "message": "Not found", "code": "not_found" } })),
    }
}

#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    idempotent: bool,
}

fn answer(status: u16, body: Value) -> Response {
    (StatusCode::from_u16(status).expect("status"), axum::Json(body)).into_response()
}

fn gateway(old: bool) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let log = seen.clone();
    let (ready, port) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let app = Router::new().fallback(move |request: Request| {
                let log = log.clone();
                async move {
                    let method = request.method().to_string();
                    let path = request.uri().path().to_string();
                    let idempotent = request.headers().contains_key("idempotency-key");
                    log.lock().expect("log").push(Seen {
                        method: method.clone(),
                        path: path.clone(),
                        idempotent,
                    });
                    route(&method, &path, old)
                }
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
            ready.send(listener.local_addr().expect("addr").port()).expect("ready");
            axum::serve(listener, app).await.expect("serve");
        });
    });
    let port = port.recv().expect("port");
    (format!("http://127.0.0.1:{port}"), seen)
}

struct Run {
    code: i32,
    out: String,
    err: String,
    seen: Vec<Seen>,
}

impl Run {
    fn deletes(&self) -> Vec<&str> {
        self.seen
            .iter()
            .filter(|call| call.method == "DELETE")
            .map(|call| call.path.trim_start_matches("/v1/cloud/machines/"))
            .collect()
    }
}

fn run(argv: &[&str]) -> Run {
    run_against(argv, false)
}

fn run_against(argv: &[&str], old: bool) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "nexus-machines-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let (url, seen) = gateway(old);
    std::fs::create_dir_all(&dir).expect("dir");
    let config_path = dir.join("config.json");
    std::fs::write(
        &config_path,
        json!({ "url": url, "apiKey": "nx_test", "kind": "api", "org": "acme" }).to_string(),
    )
    .expect("config");
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = Context {
        config_path,
        io: Box::new(capture.clone()),
        color: false,
        env: HashMap::new(),
        poll_ms: Some(0),
        hostname: None,
        cwd: dir,
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    };
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let code = run_cli(&argv, &ctx);
    let seen = seen.lock().expect("seen").clone();
    let out = capture.0.out.borrow().join("\n");
    let err = capture.0.err.borrow().join("\n");
    Run { code, out, err, seen }
}

fn line(out: &str, id: &str) -> String {
    out.lines()
        .find(|line| line.contains(id))
        .unwrap_or_default()
        .to_string()
}

fn ids(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|line| line.split_whitespace().find(|word| word.starts_with("cm_")))
        .map(String::from)
        .collect()
}

#[test]
fn lists_your_machines_with_their_state_and_why_one_sleeps() {
    let listed = run(&["machines"]);
    assert_eq!(listed.code, 0, "{}", listed.err);
    let call = listed.seen.last().expect("a call");
    assert_eq!(
        (call.method.as_str(), call.path.as_str()),
        ("GET", "/v1/cloud/machines")
    );
    let first = line(&listed.out, "cm_1");
    assert!(
        first.contains("ready") && first.contains("live") && first.contains("Fix the sidebar flicker"),
        "{}",
        listed.out
    );
    let second = line(&listed.out, "cm_2");
    for text in ["sleeping", "archived", "in ", "idle", "Cloud"] {
        assert!(second.contains(text), "{text}: {}", listed.out);
    }
    assert!(line(&listed.out, "cm_5").contains("no session"), "{}", listed.out);

    let json_out = run(&["machines", "--json"]);
    let printed: Value = serde_json::from_str(&json_out.out).expect("json");
    assert_eq!(printed["machines"][1]["id"], "cm_2");
}

#[test]
fn an_older_gateway_lists_without_the_session_columns() {
    let listed = run_against(&["machines"], true);
    assert_eq!(listed.code, 0, "{}", listed.err);
    assert!(
        !listed.out.contains("Session state") && !listed.out.contains("Restorable"),
        "{}",
        listed.out
    );
    assert!(line(&listed.out, "cm_2").contains("sleeping"), "{}", listed.out);
}

#[test]
fn filters_the_list_by_state_and_by_session() {
    let sleeping = run(&["machines", "list", "--state", "sleeping"]);
    assert_eq!(sleeping.code, 0, "{}", sleeping.err);
    assert_eq!(ids(&sleeping.out), ["cm_2", "cm_3"], "{}", sleeping.out);

    // A bot's machine has no session either, and is never an orphan.
    let orphans = run(&["machines", "list", "--orphans", "--json"]);
    let printed: Value = serde_json::from_str(&orphans.out).expect("json");
    let listed: Vec<&str> = printed["machines"]
        .as_array()
        .expect("machines")
        .iter()
        .filter_map(|machine| machine["id"].as_str())
        .collect();
    assert_eq!(listed, ["cm_3", "cm_5"]);

    assert_eq!(run(&["machines", "list", "--state"]).code, 2);
}

#[test]
fn shows_one_machine() {
    let shown = run(&["machines", "show", "cm_2"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    for text in [
        "cm_2",
        "sleeping",
        "Session state",
        "archived",
        "Archived",
        "Asleep",
        "Restorable until",
        "2099-01-01 00:00 UTC",
        "idle",
        "offline",
    ] {
        assert!(shown.out.contains(text), "{text}: {}", shown.out);
    }
}

#[test]
fn puts_a_machine_to_sleep_with_an_idempotency_key() {
    let slept = run(&["machines", "sleep", "cm_1"]);
    assert_eq!(slept.code, 0, "{}", slept.err);
    let call = slept.seen.last().expect("a call");
    assert_eq!(
        (call.method.as_str(), call.path.as_str(), call.idempotent),
        ("POST", "/v1/cloud/machines/cm_1/sleep", true)
    );
    assert!(
        slept
            .out
            .ends_with(" cm_1 is going to sleep: its disk is kept and its running time stops."),
        "{}",
        slept.out
    );
}

#[test]
fn wakes_a_sleeping_machine() {
    let woken = run(&["machines", "wake", "cm_2"]);
    assert_eq!(woken.code, 0, "{}", woken.err);
    let call = woken.seen.last().expect("a call");
    assert_eq!(
        (call.method.as_str(), call.path.as_str(), call.idempotent),
        ("POST", "/v1/cloud/machines/cm_2/wake", true)
    );
    assert!(woken.out.contains("cm_2 is waking up"), "{}", woken.out);
}

#[test]
fn says_when_a_machine_cannot_wake_yet_or_ever() {
    let stopping = run(&["machines", "wake", "cm_6"]);
    assert_eq!(stopping.code, 1);
    assert!(
        stopping.err.contains("still going to sleep") && stopping.err.contains("Try again in a minute"),
        "{}",
        stopping.err
    );
    let stopping_json = run(&["machines", "wake", "cm_6", "--json"]);
    let error: Value = serde_json::from_str(&stopping_json.err).expect("json error");
    assert_eq!(error["error"]["code"], "cloud_machine_stopping");

    for id in ["cm_7", "cm_9"] {
        let gone = run(&["machines", "wake", id, "--json"]);
        assert_eq!(gone.code, 1, "{id}");
        let error: Value = serde_json::from_str(&gone.err).expect("json error");
        assert_eq!(error["error"]["code"], "machine_gone", "{id}");
        assert!(
            error["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("disk expired") && message.contains("cannot be restored")),
            "{id}: {}",
            gone.err
        );
    }
}

#[test]
fn deletes_machines_by_id_and_counts_one_already_gone_as_deleted() {
    let deleted = run(&["machines", "delete", "cm_1", "cm_9"]);
    assert_eq!(deleted.code, 0, "{}", deleted.err);
    assert_eq!(deleted.deletes(), ["cm_1", "cm_9"]);
    assert!(deleted.out.contains("Deleted cm_1."), "{}", deleted.out);
    assert!(deleted.out.contains("cm_9 was already deleted."), "{}", deleted.out);

    let failed = run(&["machines", "delete", "cm_8", "cm_1", "--json"]);
    assert_eq!(failed.code, 1);
    let printed: Value = serde_json::from_str(&failed.out).expect("json");
    assert_eq!(
        printed,
        json!({
            "dryRun": false, "selected": ["cm_8", "cm_1"], "deleted": ["cm_1"],
            "failed": [{ "id": "cm_8", "error": "Not your machine" }],
        })
    );
}

#[test]
fn a_bulk_delete_only_lists_what_it_would_delete_without_confirm() {
    for extra in [&[][..], &["--dry-run"], &["--dry-run", "--confirm", "DELETE"]] {
        let mut argv = vec!["machines", "delete", "--archived", "--orphans"];
        argv.extend_from_slice(extra);
        let listed = run(&argv);
        assert_eq!(listed.code, 0, "{extra:?}: {}", listed.err);
        assert!(listed.deletes().is_empty(), "{extra:?}");
        assert_eq!(ids(&listed.out), ["cm_2", "cm_3", "cm_5"], "{extra:?}: {}", listed.out);
        assert!(listed.out.contains("Nothing was deleted"), "{}", listed.out);
    }

    let older = run(&[
        "machines",
        "delete",
        "--orphans",
        "--sleeping",
        "--older-than",
        "7d",
        "--json",
    ]);
    assert_eq!(older.code, 0, "{}", older.err);
    let printed: Value = serde_json::from_str(&older.out).expect("json");
    assert_eq!(
        printed,
        json!({ "dryRun": true, "selected": ["cm_2", "cm_3"], "deleted": [], "failed": [] })
    );
}

#[test]
fn a_confirmed_bulk_delete_deletes_what_it_picks_and_never_a_bots_machine() {
    let deleted = run(&["machines", "delete", "--orphans", "--confirm", "DELETE", "--json"]);
    assert_eq!(deleted.code, 0, "{}", deleted.err);
    assert_eq!(deleted.deletes(), ["cm_3", "cm_5"]);
    let printed: Value = serde_json::from_str(&deleted.out).expect("json");
    assert_eq!(
        printed,
        json!({ "dryRun": false, "selected": ["cm_3", "cm_5"], "deleted": ["cm_3", "cm_5"], "failed": [] })
    );

    let sleeping = run(&["machines", "delete", "--sleeping", "--confirm", "DELETE"]);
    assert_eq!(sleeping.code, 0, "{}", sleeping.err);
    assert_eq!(sleeping.deletes(), ["cm_2", "cm_3"]);
}

#[test]
fn a_pick_by_session_refuses_on_a_gateway_that_does_not_say_sessions() {
    for pick in ["--archived", "--orphans"] {
        let refused = run_against(&["machines", "delete", pick, "--confirm", "DELETE", "--json"], true);
        assert_eq!(refused.code, 1, "{pick}");
        assert!(refused.deletes().is_empty(), "{pick}");
        let error: Value = serde_json::from_str(&refused.err).expect("json error");
        assert_eq!(error["error"]["code"], "machines_session_state_unavailable", "{pick}");
    }
    // --sleeping needs no session state.
    let sleeping = run_against(&["machines", "delete", "--sleeping", "--json"], true);
    assert_eq!(sleeping.code, 0, "{}", sleeping.err);
}

#[test]
fn refuses_a_missing_id_an_unknown_verb_and_a_machine_that_is_not_yours() {
    let missing = run(&["machines", "sleep"]);
    assert_eq!(missing.code, 2);
    assert!(
        missing.err.contains("Usage: nexus machines sleep <id>"),
        "{}",
        missing.err
    );
    assert_eq!(run(&["machines", "wake"]).code, 2);
    assert_eq!(run(&["machines", "reboot"]).code, 2);
    let other = run(&["machines", "show", "cm_9"]);
    assert_eq!(other.code, 1);
    assert!(other.err.contains("Not found"), "{}", other.err);
}

#[test]
fn refuses_a_delete_it_cannot_read_and_sends_nothing() {
    for argv in [
        &["machines", "delete"][..],
        &["machines", "delete", "cm_1", "--orphans"],
        &["machines", "delete", "cm_1", "--older-than", "7d"],
        &["machines", "delete", "--sleeping", "--older-than", "7w"],
        &["machines", "delete", "--sleeping", "--confirm", "delete"],
        &["machines", "delete", "--sleeping", "--confirm"],
    ] {
        let refused = run(argv);
        assert_eq!(refused.code, 2, "{argv:?}: {}", refused.err);
        assert!(refused.deletes().is_empty(), "{argv:?}");
    }
}
