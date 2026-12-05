//! `nexus agent trust` against a stand-in Gateway and agent API: what it sends, and what it prints.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};

const KEY: &str = "nx_me";

/// What the stand-in's settings answer: today's server, or one from before trust.
#[derive(Clone, Copy, PartialEq)]
enum Server {
    Trust,
    Older,
}

type Seen = Arc<Mutex<Vec<(String, String, Value)>>>;

fn members() -> Value {
    json!({ "members": [
        { "userId": "u_me", "email": "me@acme.test", "name": "Me" },
        { "userId": "u_ana", "email": "ana@acme.test", "name": "Ana" },
        { "userId": "u_bo", "email": "bo@acme.test" },
    ] })
}

/// The settings after a `PUT`: each set level, capped at `replies`.
fn view(trust: &[(&str, &str)]) -> Value {
    let rank = |level: &str| {
        ["never", "ask_first", "replies", "trusted"]
            .iter()
            .position(|l| *l == level)
    };
    let entries: Vec<Value> = trust
        .iter()
        .map(|(user, level)| {
            let effective = if rank(level) > rank("replies") {
                "replies"
            } else {
                level
            };
            json!({ "userId": user, "level": level, "effective": effective, "since": "2026-12-04T10:00:00.000Z" })
        })
        .collect();
    json!({ "signOff": true, "trustCap": "replies", "trust": entries })
}

fn stand_in(server: Server) -> (String, Seen) {
    let seen: Seen = Arc::default();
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
                    let path = request.uri().path().to_string();
                    let method = request.method().to_string();
                    let bytes: Bytes = axum::body::to_bytes(request.into_body(), usize::MAX)
                        .await
                        .unwrap_or_default();
                    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                    log.lock().expect("log").push((method.clone(), path.clone(), body.clone()));
                    match (method.as_str(), path.as_str()) {
                        ("GET", "/v1/orgs/members") => axum::Json(members()).into_response(),
                        ("GET", "/v1/auth/whoami") => axum::Json(json!({ "userId": "u_me" })).into_response(),
                        (_, "/agent/approvals/settings" | "/v1/agent/approvals/settings") if server == Server::Older => {
                            axum::Json(json!({ "signOff": true })).into_response()
                        }
                        ("GET", "/agent/approvals/settings" | "/v1/agent/approvals/settings") => {
                            axum::Json(view(&[("u_ana", "trusted"), ("u_bo", "never")])).into_response()
                        }
                        ("PUT", "/agent/approvals/settings" | "/v1/agent/approvals/settings") => {
                            let set: Vec<(String, String)> = body["trust"]
                                .as_object()
                                .map(|trust| {
                                    trust
                                        .iter()
                                        .map(|(user, level)| (user.clone(), level.as_str().unwrap_or("").to_string()))
                                        .collect()
                                })
                                .unwrap_or_default();
                            if set.iter().any(|(_, level)| level == "always") {
                                let refusal = json!({ "error": "invalid_trust", "detail": "A level is never, ask_first, replies or trusted." });
                                return (StatusCode::BAD_REQUEST, axum::Json(refusal)).into_response();
                            }
                            let pairs: Vec<(&str, &str)> =
                                set.iter().map(|(user, level)| (user.as_str(), level.as_str())).collect();
                            axum::Json(view(&pairs)).into_response()
                        }
                        _ => StatusCode::NOT_FOUND.into_response(),
                    }
                }
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
            ready.send(listener.local_addr().expect("addr").port()).expect("ready");
            axum::serve(listener, app).await.expect("serve");
        });
    });
    (format!("http://127.0.0.1:{}", port.recv().expect("port")), seen)
}

struct Run {
    code: i32,
    out: String,
    err: String,
    seen: Vec<(String, String, Value)>,
}

/// The stand-in is both the CLI's Gateway and, unless `via_gateway`, the agent API at `NEXUS_AGENTS_API_URL`.
fn run(argv: &[&str], server: Server, via_gateway: bool) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "nexus-agent-trust-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("dir");
    let config_path = dir.join("config.json");
    let (url, seen) = stand_in(server);
    let config = json!({ "url": url, "apiKey": KEY, "kind": "cli", "org": "acme" });
    std::fs::write(&config_path, config.to_string()).expect("config");
    let mut env = HashMap::new();
    if via_gateway {
        env.insert("NEXUS_AGENT_VIA_GATEWAY".to_string(), "on".to_string());
    } else {
        env.insert("NEXUS_AGENTS_API_URL".to_string(), url);
    }
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = Context {
        config_path,
        io: Box::new(capture.clone()),
        color: false,
        env,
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
    let captured = &capture.0;
    let (out, err) = (captured.out.borrow().join("\n"), captured.err.borrow().join("\n"));
    let seen = seen.lock().expect("seen").clone();
    Run { code, out, err, seen }
}

#[test]
fn list_prints_the_cap_and_each_colleague_by_name() {
    for argv in [&["agent", "trust"][..], &["agent", "trust", "list"]] {
        let r = run(argv, Server::Trust, false);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(r.seen[0].0, "GET");
        assert_eq!(r.seen[0].1, "/agent/approvals/settings");
        assert!(r.out.contains("Your organization allows up to Replies."), "{}", r.out);
        assert!(
            r.out
                .contains("Ana (ana@acme.test)  Trusted (acts as Replies: your organization allows up to Replies)"),
            "{}",
            r.out
        );
        assert!(r.out.contains("bo@acme.test  Never"), "{}", r.out);
    }

    let printed = run(&["agent", "trust", "--json"], Server::Trust, false);
    let view: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(view["trustCap"], "replies");
    assert_eq!(view["trust"][0]["userId"], "u_ana");
}

#[test]
fn an_older_server_without_trust_lists_everyone_as_ask_first() {
    let r = run(&["agent", "trust"], Server::Older, false);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("Everyone is Ask first"), "{}", r.out);
    assert!(!r.out.contains("allows up to"), "{}", r.out);
    // No entries: no members lookup.
    assert_eq!(r.seen.len(), 1);
}

#[test]
fn set_puts_the_level_for_the_member_an_email_names() {
    let r = run(
        &["agent", "trust", "set", "ANA@acme.test", "trusted"],
        Server::Trust,
        false,
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let put = r.seen.iter().find(|(method, ..)| method == "PUT").expect("put");
    assert_eq!(put.1, "/agent/approvals/settings");
    assert_eq!(put.2, json!({ "trust": { "u_ana": "trusted" } }));
    assert!(
        r.out
            .contains("Ana (ana@acme.test) is now Trusted (acts as Replies: your organization allows up to Replies)."),
        "{}",
        r.out
    );

    let first = run(&["agent", "trust", "set", "u_bo", "ask-first"], Server::Trust, true);
    assert_eq!(first.code, 0, "{}", first.err);
    let put = first.seen.iter().find(|(method, ..)| method == "PUT").expect("put");
    assert_eq!(put.1, "/v1/agent/approvals/settings");
    assert_eq!(put.2, json!({ "trust": { "u_bo": "ask_first" } }));
    assert!(first.out.contains("bo@acme.test is now Ask first."), "{}", first.out);
    assert!(first.out.contains("Every message waits for your OK."), "{}", first.out);
}

#[test]
fn set_refuses_a_stranger_yourself_and_a_bad_level_before_any_change() {
    let stranger = run(
        &["agent", "trust", "set", "cy@acme.test", "trusted"],
        Server::Trust,
        false,
    );
    assert_eq!(stranger.code, 1);
    assert!(
        stranger.err.contains("cy@acme.test is not a member"),
        "{}",
        stranger.err
    );

    let me = run(
        &["agent", "trust", "set", "me@acme.test", "trusted"],
        Server::Trust,
        false,
    );
    assert_eq!(me.code, 1);
    assert!(me.err.contains("You cannot set trust for yourself."), "{}", me.err);

    let bad = run(
        &["agent", "trust", "set", "ana@acme.test", "always"],
        Server::Trust,
        false,
    );
    assert_eq!(bad.code, 2);
    assert!(bad.seen.is_empty());

    for r in [stranger, me] {
        assert!(r.seen.iter().all(|(method, ..)| method == "GET"));
    }
}
