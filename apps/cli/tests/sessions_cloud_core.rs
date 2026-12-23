//! `nexus sessions` on cloud sessions that already run: over the core protocol, against its fake server, and over REST
//! when Gateway has the protocol off.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};

const ID: &str = "cs_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "cs_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn row(id: &str, title: &str, place: &str) -> Value {
    json!({
        "id": id, "kind": "code", "title": title, "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": place}, "org": null, "project": null, "agent": "claude", "model": "opus", "parent": null,
        "archived": false, "createdAt": "2026-12-21T07:00:00Z", "updatedAt": "2026-12-21T07:00:00Z",
    })
}

/// One whole turn: `noise` tool events make it longer than a page.
fn turn(number: usize, noise: usize) -> Vec<Value> {
    let id = format!("tu_{number}");
    let mut events = vec![
        json!({"kind": "user", "text": format!("Question {number}")}),
        json!({"kind": "turnStart", "turnId": id}),
    ];
    events
        .extend((0..noise).map(|n| json!({"kind": "thinking", "id": format!("th_{n}"), "text": "…", "parent": null})));
    events
        .push(json!({"kind": "text", "id": format!("m_{number}"), "text": format!("Answer {number}"), "parent": null}));
    events.push(end(&id, "completed"));
    events
}

fn end(turn: &str, status: &str) -> Value {
    json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": null, "durationMs": 5, "error": null})
}

fn answer(status: u16, body: Value) -> Response {
    (StatusCode::from_u16(status).expect("status"), axum::Json(body)).into_response()
}

/// The REST half: one session with `events` as its history.
fn rest(request: &Request, events: &[Value]) -> Response {
    let session = json!({
        "id": ID, "state": "running", "title": "Fix the login", "agent": "claude", "model": "opus",
        "machine": {"id": "cm_1"}, "threadId": "t_1",
    });
    let path = request.uri().path();
    if path == "/v1/core" {
        return answer(503, json!({"error": {"code": "core_socket_off", "message": "Off."}}));
    }
    if path == "/v1/sessions" {
        return answer(200, json!({"sessions": [session]}));
    }
    if path == format!("/v1/sessions/{ID}") || path == format!("/v1/sessions/{ID}/messages") {
        return answer(200, session);
    }
    if path == "/v1/cloud/machines/cm_1/history/t_1/events" {
        let query = request.uri().query().unwrap_or_default();
        let number = |name: &str| {
            let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            let value = pairs
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.parse::<usize>().ok());
            value.expect("a number")
        };
        let page: Vec<Value> = events
            .iter()
            .enumerate()
            .skip(number("after"))
            .take(number("limit"))
            .map(|(at, event)| json!({"seq": at + 1, "at": 0, "body": event.to_string()}))
            .collect();
        return answer(
            200,
            json!({"enabled": true, "firstSeq": 1, "lastSeq": events.len(), "events": page}),
        );
    }
    answer(404, json!({"error": {"code": "not_found", "message": "No such route"}}))
}

struct Gateway {
    url: String,
    /// The fake server's own address, to drive it.
    fake: String,
    /// `METHOD path` of each REST request.
    seen: Arc<Mutex<Vec<String>>>,
    runtime: tokio::runtime::Runtime,
}

impl Gateway {
    /// One address, as Gateway has: the socket goes to the fake server, the rest to REST. With `core` off, REST answers
    /// the socket's address too.
    fn new(events: Vec<Value>, core: bool) -> Gateway {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let (url, fake) = runtime.block_on(async {
            let fake = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let fake_at = fake.local_addr().expect("address");
            drop(nexus_task::spawn(nexus_protocol_fake::serve::serve(fake)));
            let plain = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let plain_at = plain.local_addr().expect("address");
            let (log, history) = (seen.clone(), Arc::new(events.clone()));
            let app = Router::new().fallback(move |request: Request| {
                let (log, history) = (log.clone(), history.clone());
                async move {
                    let line = format!("{} {}", request.method(), request.uri().path());
                    log.lock().expect("log").push(line);
                    rest(&request, &history)
                }
            });
            drop(nexus_task::spawn(async move { axum::serve(plain, app).await }));
            let front = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let url = format!("http://{}", front.local_addr().expect("address"));
            drop(nexus_task::spawn(async move {
                while let Ok((mut stream, _)) = front.accept().await {
                    drop(nexus_task::spawn(async move {
                        const SOCKET: &[u8] = b"GET /v1/core";
                        let mut start = [0; SOCKET.len()];
                        while stream
                            .peek(&mut start)
                            .await
                            .is_ok_and(|read| read > 0 && read < SOCKET.len())
                        {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        let to = if core && start == SOCKET { fake_at } else { plain_at };
                        let mut server = TcpStream::connect(to).await.expect("the server");
                        let _ = copy_bidirectional(&mut stream, &mut server).await;
                    }));
                }
            }));
            (url, format!("ws://{fake_at}/v1/core/test"))
        });
        let gateway = Gateway {
            url,
            fake,
            seen,
            runtime,
        };
        gateway.test(json!({"setup": {"token": "nx_me", "sessions": [
            {"row": row(ID, "Fix the login", "cloud"), "events": events},
            {"row": row(OTHER, "On my computer", "local")},
        ]}}));
        gateway
    }

    /// Drives the fake server.
    fn test(&self, action: Value) {
        self.runtime.block_on(drive(&self.fake, action));
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("log").clone()
    }

    fn run(&self, argv: &[&str], poll_ms: u64, env: &[(&str, &str)]) -> (i32, String, String) {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "nexus-sessions-core-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let config_path = dir.join("config.json");
        let config = json!({"url": self.url, "apiKey": "nx_me", "kind": "cli", "org": "acme"});
        std::fs::write(&config_path, config.to_string()).expect("config");
        let capture = Capture(std::rc::Rc::new(Captured::default()));
        let ctx = Context {
            config_path,
            io: Box::new(capture.clone()),
            color: false,
            env: env
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect::<HashMap<_, _>>(),
            poll_ms: Some(poll_ms),
            hostname: None,
            cwd: dir.clone(),
            interactive: false,
            exe_path: None,
            columns: None,
            picker: false,
        };
        let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
        let code = run_cli(&argv, &ctx);
        let _ = std::fs::remove_dir_all(&dir);
        let out = capture.0.out.borrow().join("\n");
        let err = capture.0.err.borrow().join("\n");
        (code, out, err)
    }
}

async fn drive(fake: &str, action: Value) {
    use futures::{SinkExt as _, StreamExt as _};
    use tokio_tungstenite::tungstenite::Message;
    let (mut socket, _) = tokio_tungstenite::connect_async(fake).await.expect("the fake server");
    let frame = json!({"test": action}).to_string();
    socket.send(Message::text(frame)).await.expect("send");
    socket.next().await.expect("an answer").expect("a frame");
}

/// The last turns come from the end of a long history, the same over the socket and over REST.
#[test]
fn show_gives_the_last_turns_over_both_ways() {
    let events: Vec<Value> = (1..=4).flat_map(|number| turn(number, 130)).collect();
    let mut shown = Vec::new();
    for core in [true, false] {
        let gateway = Gateway::new(events.clone(), core);
        let (code, out, err) = gateway.run(&["sessions", "show", ID, "--turns", "2", "--json"], 0, &[]);
        assert_eq!(code, 0, "{err}");
        let value: Value = serde_json::from_str(&out).expect("json");
        assert_eq!(value["status"], "idle");
        assert_eq!(
            value["turns"],
            json!([
                {"prompt": "Question 3", "answer": "Answer 3", "status": "completed", "error": null},
                {"prompt": "Question 4", "answer": "Answer 4", "status": "completed", "error": null},
            ])
        );
        assert_eq!(gateway.seen().is_empty(), core, "{:?}", gateway.seen());
        let (_, text, _) = gateway.run(&["sessions", "show", ID, "--turns", "1"], 0, &[]);
        shown.push(text);
    }
    assert_eq!(
        shown[0],
        format!("Fix the login\nidle · claude · opus · {ID}\n\n› Question 4\nAnswer 4\ncompleted")
    );
    assert_eq!(shown[0], shown[1]);
}

/// The poll is a minute, so only the session's own events can end this wait in time.
#[test]
fn wait_ends_when_the_turn_does() {
    for (last, code, says) in [
        (end("tu_1", "completed"), 0, "finished"),
        (end("tu_1", "interrupted"), 1, "was stopped"),
        (
            json!({"kind": "approval", "requestId": "rq_1", "toolUseId": null, "tool": "Bash", "input": {},
                "title": null, "description": null, "suggestions": [], "parent": null}),
            3,
            "needs approval: nexus sessions show",
        ),
    ] {
        let mut events = turn(1, 0);
        events.pop();
        let gateway = Gateway::new(events, true);
        let fake = gateway.fake.clone();
        drop(nexus_task::SpawnBoxed::spawn_boxed(
            gateway.runtime.handle(),
            async move {
                tokio::time::sleep(Duration::from_millis(500)).await;
                drive(&fake, json!({"emit": {"session": ID, "event": last}})).await;
            },
        ));
        let started = Instant::now();
        let (ended, out, err) = gateway.run(&["sessions", "wait", ID, "--timeout", "50"], 60_000, &[]);
        assert_eq!(ended, code, "{out}{err}");
        assert!(
            format!("{out}{err}").contains(&format!("session {ID} {says}")),
            "{out}{err}"
        );
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
        assert!(gateway.seen().is_empty(), "{:?}", gateway.seen());
    }
}

#[test]
fn wait_works_without_the_protocol_and_names_an_unknown_session() {
    let gateway = Gateway::new(turn(1, 0), false);
    let (code, out, err) = gateway.run(&["sessions", "wait", ID], 0, &[]);
    assert_eq!(
        (code, out.as_str()),
        (0, format!("session {ID} finished").as_str()),
        "{err}"
    );
    for core in [true, false] {
        let gateway = Gateway::new(Vec::new(), core);
        let unknown = "cs_cccccccccccccccccccccccccccccccccccccccc";
        let (code, _, err) = gateway.run(&["sessions", "wait", unknown], 60_000, &[]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(&format!("No session {unknown}.")), "{err}");
    }
}

#[test]
fn a_message_goes_out_once_over_the_way_there_is() {
    for core in [true, false] {
        let gateway = Gateway::new(turn(1, 0), core);
        let (code, out, err) = gateway.run(&["sessions", "send", ID, "Now the tests"], 0, &[]);
        assert_eq!((code, out.as_str()), (0, format!("Sent to {ID}.").as_str()), "{err}");
        let posts = gateway.seen().iter().filter(|line| line.starts_with("POST")).count();
        assert_eq!(posts, usize::from(!core));
        if core {
            let (_, out, _) = gateway.run(&["sessions", "show", ID, "--turns", "1"], 0, &[]);
            assert!(out.contains("› Now the tests"), "{out}");
        }
    }
}

/// An agent's words never reach a cloud session as the person's, and `stop` never ends the whole session.
#[test]
fn what_cannot_be_done_changes_nothing() {
    let gateway = Gateway::new(turn(1, 0), true);
    for argv in [&["sessions", "send", ID, "Hi"][..], &["sessions", "stop", ID][..]] {
        let (code, _, err) = gateway.run(argv, 0, &[("NEXUS_SESSION_ID", "t_1")]);
        assert_eq!(code, 1);
        assert!(err.contains("Nothing was done"), "{err}");
    }
    assert!(gateway.seen().is_empty(), "{:?}", gateway.seen());
    let gateway = Gateway::new(turn(1, 0), false);
    let (code, _, err) = gateway.run(&["sessions", "stop", ID], 0, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("Nothing was stopped"), "{err}");
    let seen = gateway.seen();
    assert!(seen.iter().all(|line| line.starts_with("GET")), "{seen:?}");
}

#[test]
fn stop_ends_the_running_turn() {
    let mut events = turn(1, 0);
    events.pop();
    let gateway = Gateway::new(events, true);
    let (code, out, err) = gateway.run(&["sessions", "stop", ID], 0, &[]);
    assert_eq!((code, out.as_str()), (0, format!("Stopped {ID}.").as_str()), "{err}");
    let (_, out, _) = gateway.run(&["sessions", "show", ID, "--json"], 0, &[]);
    let value: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["turns"][0]["status"], "interrupted", "{value}");
    assert!(gateway.seen().is_empty(), "{:?}", gateway.seen());
}

/// With two questions open the person names one, and an agent never answers for them.
#[test]
fn an_answer_goes_to_the_question_the_person_named() {
    let mut events = turn(1, 0);
    events.pop();
    for (id, command) in [("rq_1", "echo one"), ("rq_2", "echo two")] {
        events.push(
            json!({"kind": "approval", "requestId": id, "toolUseId": null, "tool": "Bash",
            "input": {"command": command}, "title": null, "description": null, "suggestions": [], "parent": null}),
        );
    }
    let gateway = Gateway::new(events, true);
    let (code, _, err) = gateway.run(&["sessions", "answer", ID, "yes"], 0, &[("NEXUS_SESSION_ID", "t_1")]);
    assert_eq!(code, 1, "{err}");
    let (code, _, err) = gateway.run(&["sessions", "answer", ID, "yes"], 0, &[]);
    assert_eq!(code, 1);
    assert!(err.contains("asks 2 things. Nothing was answered."), "{err}");
    let asks = |gateway: &Gateway| {
        let (_, out, _) = gateway.run(&["sessions", "show", ID, "--json"], 0, &[]);
        let value: Value = serde_json::from_str(&out).expect("json");
        value["asks"].clone()
    };
    assert_eq!(asks(&gateway).as_array().map(Vec::len), Some(2));
    let (code, out, err) = gateway.run(&["sessions", "answer", ID, "no", "--request", "rq_2"], 0, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("Refused:"), "{out}");
    let left = asks(&gateway);
    assert_eq!(left[0]["requestId"], "rq_1", "{left}");
    assert_eq!(left[0]["input"]["command"], "echo one", "{left}");
    let (code, out, err) = gateway.run(&["sessions", "answer", ID, "yes"], 0, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("Allowed:"), "{out}");
    assert!(asks(&gateway).is_null());
}

#[test]
fn list_gives_the_cloud_sessions_only() {
    for core in [true, false] {
        let gateway = Gateway::new(Vec::new(), core);
        let (code, out, err) = gateway.run(&["sessions", "list", "--cloud"], 0, &[]);
        assert_eq!(code, 0, "{err}");
        let status = if core { "idle   " } else { "running" };
        assert_eq!(out, format!("{ID}  {status}     Fix the login"));
        let (code, _, _) = gateway.run(&["sessions", "list", "--cloud", "--pr", "acme/web#1"], 0, &[]);
        assert_eq!(code, 2);
    }
}
