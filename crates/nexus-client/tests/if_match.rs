//! Both clients send `If-Match` on an edit of an editable resource, against a stand-in Gateway that
//! versions `/v1/orgs/settings` and a chat session as the real one does: 428 without `If-Match`, 412 with a stale one,
//! and a chat message raises its session's version.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use nexus_client::{Client, ClientOptions};
use serde_json::json;

fn etag(version: u64) -> String {
    format!("\"{version}\"")
}

async fn read(State(version): State<Arc<AtomicU64>>) -> Response {
    let current = version.load(Ordering::SeqCst);
    (
        [(header::ETAG, etag(current))],
        axum::Json(json!({ "version": current })),
    )
        .into_response()
}

async fn edit(State(version): State<Arc<AtomicU64>>, headers: HeaderMap) -> Response {
    let Some(sent) = headers.get(header::IF_MATCH).and_then(|v| v.to_str().ok()) else {
        let error = json!({ "error": { "message": "send If-Match", "code": "if_match_required" } });
        return (StatusCode::PRECONDITION_REQUIRED, axum::Json(error)).into_response();
    };
    let current = version.load(Ordering::SeqCst);
    if sent != etag(current) {
        let error = json!({ "error": { "message": "it changed", "code": "version_mismatch" } });
        return (
            StatusCode::PRECONDITION_FAILED,
            [(header::ETAG, etag(current))],
            axum::Json(error),
        )
            .into_response();
    }
    version.store(current + 1, Ordering::SeqCst);
    (
        [(header::ETAG, etag(current + 1))],
        axum::Json(json!({ "version": current + 1 })),
    )
        .into_response()
}

/// A note whose first edit needs no `If-Match`, so a client without a way to send its own still learns its ETag: every
/// later edit is [`edit`].
async fn edit_once(State(version): State<Arc<AtomicU64>>, headers: HeaderMap) -> Response {
    if version.load(Ordering::SeqCst) == 1 && !headers.contains_key(header::IF_MATCH) {
        version.store(2, Ordering::SeqCst);
        return ([(header::ETAG, etag(2))], axum::Json(json!({ "version": 2 }))).into_response();
    }
    edit(State(version), headers).await
}

/// A chat message: it raises its session's version, as the Gateway's message count does.
async fn message(State(version): State<Arc<AtomicU64>>) -> Response {
    version.fetch_add(1, Ordering::SeqCst);
    axum::Json(json!({ "ok": true })).into_response()
}

async fn serve() -> String {
    let session = Router::new()
        .route(SESSION, get(read).patch(edit))
        .route("/v1/chat/sessions/s1/messages", axum::routing::post(message))
        .with_state(Arc::new(AtomicU64::new(1)));
    // A bot's note: edited at its own path, read only elsewhere, so it serves no GET here.
    let note = Router::new()
        .route(NOTE, axum::routing::put(edit))
        .with_state(Arc::new(AtomicU64::new(1)));
    let note_once = Router::new()
        .route(NOTE_ONCE, axum::routing::put(edit_once))
        .with_state(Arc::new(AtomicU64::new(1)));
    let app = Router::new()
        .route(PATH, get(read).put(edit))
        .route("/unversioned", get(|| async { axum::Json(json!({"enabled":true})) }))
        .route("/invalid", get(|| async { "not json" }))
        .with_state(Arc::new(AtomicU64::new(1)))
        .merge(session)
        .merge(note)
        .merge(note_once);
    listen(app).await
}

async fn listen(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    nexus_task::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    url
}

const PATH: &str = nexus_client::team::ORG_SETTINGS;
const SESSION: &str = "/v1/chat/sessions/s1";
const NOTE: &str = "/v1/bots/bot_1/memory/notes/note0001";
const NOTE_ONCE: &str = "/v1/bots/bot_1/memory/notes/note0002";

/// A bot note's edit carries only its caller's revision: never one the client kept from an earlier edit's answer.
#[tokio::test]
async fn a_bot_note_edit_without_its_callers_revision_is_sent_without_one() {
    let url = serve().await;
    let client = Client::new(ClientOptions::new(&url));
    let mine = [("If-Match".to_string(), etag(1))];
    let edited = client
        .call_with(reqwest::Method::PUT, NOTE, &mine, Some(json!({})))
        .await
        .expect("an edit at the revision read");
    assert_eq!(edited["version"], 2, "its answer carried ETag \"2\"");
    let refused = client
        .put(NOTE, json!({}))
        .await
        .expect_err("no revision of the caller's: Gateway asks for one");
    assert!(
        matches!(&refused, nexus_client::Error::Core(error) if error.code.as_deref() == Some("if_match_required")),
        "{refused:?}"
    );
}

#[cfg(feature = "blocking")]
#[test]
fn the_blocking_client_sends_no_kept_version_on_a_bot_note() {
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let url = runtime.block_on(serve());
    let client = nexus_client::blocking::Client::new(ClientOptions::new(&url));
    let refused = std::thread::spawn(move || {
        // The first edit succeeds and answers ETag "2", which a kept-version client would send next.
        let edited = client.put(NOTE_ONCE, json!({})).expect("the first edit");
        assert_eq!(edited["version"], 2);
        client.put(NOTE_ONCE, json!({}))
    })
    .join()
    .expect("join")
    .expect_err("no revision of the caller's: Gateway asks for one");
    assert!(
        matches!(&refused, nexus_client::Error::Core(error) if error.code.as_deref() == Some("if_match_required")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn versioned_reads_keep_errors_and_never_fill_in_a_missing_tag() {
    let client = Client::new(ClientOptions::new(&serve().await));
    let (_, tag) = client.get_with_etag(PATH).await.expect("read settings");
    let answer = client
        .call_with(
            reqwest::Method::PUT,
            PATH,
            &[("if-match".into(), tag.expect("settings version"))],
            Some(json!({})),
        )
        .await
        .expect("write with the current version");
    assert_eq!(answer["version"], 2);
    assert_eq!(
        client
            .get_with_etag("/unversioned")
            .await
            .expect("read without a version"),
        (json!({"enabled":true}), None)
    );
    assert!(client.get_with_etag("/invalid").await.is_err());
    let error = client.get_with_etag("/absent").await.expect_err("missing route");
    assert!(matches!(error, nexus_client::Error::Core(error) if error.status == 404));
}

#[tokio::test]
async fn a_review_keeps_the_version_of_its_own_answer() {
    let url = serve().await;
    let client = Client::new(ClientOptions::new(&url));
    let (reviewed, tag) = client.get_with_etag(PATH).await.expect("read the original settings");
    assert_eq!(reviewed["version"], 1);
    assert_eq!(tag.as_deref(), Some("\"1\""));

    // Another view uses the same client. Its write and fresh read both advance the cached tag.
    client.put(PATH, json!({})).await.expect("another view saves");
    assert_eq!(client.get(PATH).await.expect("read the new settings")["version"], 2);
    let refused = client
        .call_with(
            reqwest::Method::PUT,
            PATH,
            &[("if-match".into(), tag.expect("reviewed version"))],
            Some(json!({})),
        )
        .await
        .expect_err("the review saw version 1");
    assert!(matches!(refused, nexus_client::Error::Core(error) if error.status == 412));
    assert_eq!(
        client.get(PATH).await.expect("the stale write did not apply")["version"],
        2
    );
}

#[tokio::test]
async fn an_edit_carries_the_version_its_caller_read() {
    let url = serve().await;
    let (mine, theirs) = (
        Client::new(ClientOptions::new(&url)),
        Client::new(ClientOptions::new(&url)),
    );
    // A one-shot edit reads the version first.
    assert_eq!(mine.put(PATH, json!({})).await.expect("first edit")["version"], 2);
    // Another client edits in between.
    assert_eq!(theirs.put(PATH, json!({})).await.expect("their edit")["version"], 3);
    // Mine still holds version 2: refused, not overwritten.
    let refused = mine.put(PATH, json!({})).await.expect_err("stale");
    assert!(refused.is_version_mismatch(), "{refused:?}");
    // The refusal is forgotten, so the next edit reads again and goes through.
    assert_eq!(mine.put(PATH, json!({})).await.expect("after a reload")["version"], 4);
    // A read keeps the version, and a clone shares it.
    mine.get(PATH).await.expect("read");
    assert_eq!(mine.clone().put(PATH, json!({})).await.expect("clone")["version"], 5);
}

#[tokio::test]
async fn a_message_does_not_make_the_next_rename_stale() {
    let url = serve().await;
    let client = Client::new(ClientOptions::new(&url));
    client.get(SESSION).await.expect("read the session");
    client
        .post("/v1/chat/sessions/s1/messages", json!({ "content": "hi" }))
        .await
        .expect("message");
    // The message raised the version past the one read: the rename reads it again instead of sending a stale one.
    let renamed = client.patch(SESSION, json!({ "title": "t" })).await.expect("rename");
    assert_eq!(renamed["version"], 3);
}

#[cfg(feature = "blocking")]
#[test]
fn the_blocking_client_carries_it_too() {
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let url = runtime.block_on(serve());
    let call = |client: nexus_client::blocking::Client| std::thread::spawn(move || client.put(PATH, json!({})));
    let mine = nexus_client::blocking::Client::new(ClientOptions::new(&url));
    let theirs = nexus_client::blocking::Client::new(ClientOptions::new(&url));
    assert_eq!(
        call(mine.clone()).join().expect("join").expect("first edit")["version"],
        2
    );
    assert_eq!(call(theirs).join().expect("join").expect("their edit")["version"], 3);
    let refused = call(mine.clone()).join().expect("join").expect_err("stale");
    assert!(refused.is_version_mismatch(), "{refused:?}");
    assert_eq!(call(mine).join().expect("join").expect("after a reload")["version"], 4);
}

#[tokio::test]
async fn reloading_settings_after_a_412_reads_the_new_version() {
    let url = serve().await;
    // Clients without a key have separate caches. The other edit cannot clear mine.
    let mine = Client::new(ClientOptions::new(&url));
    let theirs = Client::new(ClientOptions::new(&url));
    assert_eq!(mine.get(PATH).await.expect("settings")["version"], 1);
    assert_eq!(theirs.put(PATH, json!({})).await.expect("other edit")["version"], 2);
    let error = mine.put(PATH, json!({})).await.expect_err("stale edit");
    assert!(error.is_version_mismatch(), "{error:?}");
    assert_eq!(mine.get(PATH).await.expect("reload")["version"], 2);
    assert_eq!(
        mine.put(PATH, json!({})).await.expect("edit after reload")["version"],
        3
    );
}

#[cfg(feature = "blocking")]
#[test]
fn blocking_reload_after_a_412_reads_the_new_version() {
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let url = runtime.block_on(serve());
    let mine = nexus_client::blocking::Client::new(ClientOptions::new(&url));
    let theirs = nexus_client::blocking::Client::new(ClientOptions::new(&url));
    assert_eq!(mine.get(PATH).expect("settings")["version"], 1);
    assert_eq!(theirs.put(PATH, json!({})).expect("other edit")["version"], 2);
    assert!(mine.put(PATH, json!({})).expect_err("stale").is_version_mismatch());
    assert_eq!(mine.get(PATH).expect("reload")["version"], 2);
}

type SeenRequests = Arc<std::sync::Mutex<Vec<(&'static str, Option<String>, u16)>>>;

fn if_match_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::IF_MATCH)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

/// Return a client whose GET captured version 1 and arrived after a 412, plus the recorded requests.
async fn read_across_conflict() -> (Client, SeenRequests) {
    use tokio::sync::Notify;

    let version = Arc::new(AtomicU64::new(1));
    let seen: SeenRequests = Arc::default();
    let captured = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (ready, resume, seen_get, seen_put) = (captured.clone(), release.clone(), seen.clone(), seen.clone());
    let get_handler = move |state: State<Arc<AtomicU64>>, headers: HeaderMap| {
        let (ready, resume, seen) = (ready.clone(), resume.clone(), seen_get.clone());
        async move {
            let snapshot = read(state).await;
            seen.lock()
                .expect("seen requests")
                .push(("GET", if_match_of(&headers), snapshot.status().as_u16()));
            if snapshot.headers()[header::ETAG] == etag(1) {
                ready.notify_one();
                resume.notified().await;
            }
            snapshot
        }
    };
    let put_handler = move |state: State<Arc<AtomicU64>>, headers: HeaderMap| {
        let seen = seen_put.clone();
        async move {
            let header = if_match_of(&headers);
            let answer = edit(state, headers).await;
            seen.lock()
                .expect("seen requests")
                .push(("PUT", header, answer.status().as_u16()));
            answer
        }
    };
    let app = Router::new()
        .route(PATH, get(get_handler).put(put_handler))
        .with_state(version.clone());
    let client = Client::new(ClientOptions::new(&listen(app).await));
    let edit = async {
        captured.notified().await;
        version.store(2, Ordering::SeqCst);
        // Supply If-Match so the edit needs no preliminary GET.
        let stale = [("if-match".to_string(), etag(1))];
        let conflict = client
            .exchange(nexus_client::Method::PUT, PATH, &stale, None)
            .await
            .expect("edit");
        assert_eq!(conflict.status, 412);
        release.notify_one();
    };
    let (old, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(client.get(PATH), edit)
    })
    .await
    .expect("the edit can finish while the GET waits");
    assert_eq!(old.expect("delayed GET")["version"], 1);
    assert_eq!(
        *seen.lock().expect("seen requests"),
        vec![("GET", None, 200), ("PUT", Some(etag(1)), 412)]
    );
    (client, seen)
}

#[tokio::test]
async fn a_delayed_settings_response_cannot_poison_a_reload_after_conflict() {
    let (client, seen) = read_across_conflict().await;
    assert_eq!(client.get(PATH).await.expect("reload after delayed GET")["version"], 2);
    assert_eq!(
        client.put(PATH, json!({})).await.expect("edit after reload")["version"],
        3
    );
    assert_eq!(
        *seen.lock().expect("seen requests"),
        vec![
            ("GET", None, 200),
            ("PUT", Some(etag(1)), 412),
            ("GET", None, 200),
            ("PUT", Some(etag(2)), 200),
        ]
    );
}

#[tokio::test]
async fn an_edit_without_reloading_uses_the_delayed_reads_version() {
    let (client, seen) = read_across_conflict().await;
    let error = client.put(PATH, json!({})).await.expect_err("still editing version 1");
    assert!(error.is_version_mismatch(), "{error:?}");
    assert_eq!(
        *seen.lock().expect("seen requests"),
        vec![
            ("GET", None, 200),
            ("PUT", Some(etag(1)), 412),
            ("PUT", Some(etag(1)), 412),
        ]
    );
}

#[tokio::test]
async fn a_delayed_shared_read_keeps_its_etag_across_another_clients_412() {
    use tokio::sync::Notify;

    let state = Arc::new(std::sync::Mutex::new((
        1_u64,
        json!({ "artifacts.external.domains": { "allow": ["acme.com"], "deny": [] } }),
    )));
    let seen: SeenRequests = Arc::default();
    let captured = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (get_state, put_state) = (state.clone(), state.clone());
    let (ready, resume, seen_get, seen_put) = (captured.clone(), release.clone(), seen.clone(), seen.clone());
    let get_handler = move |headers: HeaderMap| {
        let (state, ready, resume, seen) = (get_state.clone(), ready.clone(), resume.clone(), seen_get.clone());
        async move {
            let (version, body) = state.lock().expect("state").clone();
            seen.lock()
                .expect("seen requests")
                .push(("GET", if_match_of(&headers), 200));
            if version == 1 {
                ready.notify_one();
                resume.notified().await;
            }
            ([(header::ETAG, etag(version))], axum::Json(body)).into_response()
        }
    };
    let put_handler = move |headers: HeaderMap, axum::Json(patch): axum::Json<serde_json::Value>| {
        let (state, seen) = (put_state.clone(), seen_put.clone());
        async move {
            let sent = if_match_of(&headers);
            let mut guard = state.lock().expect("state");
            if sent.as_deref() != Some(etag(guard.0).as_str()) {
                seen.lock().expect("seen requests").push(("PUT", sent, 412));
                let error = json!({ "error": { "message": "it changed", "code": "version_mismatch" } });
                return (
                    StatusCode::PRECONDITION_FAILED,
                    [(header::ETAG, etag(guard.0))],
                    axum::Json(error),
                )
                    .into_response();
            }
            if let (Some(current), Some(extra)) = (guard.1.as_object_mut(), patch.as_object()) {
                for (key, value) in extra {
                    current.insert(key.clone(), value.clone());
                }
            }
            guard.0 += 1;
            seen.lock().expect("seen requests").push(("PUT", sent, 200));
            ([(header::ETAG, etag(guard.0))], axum::Json(guard.1.clone())).into_response()
        }
    };
    let url = listen(Router::new().route(PATH, get(get_handler).put(put_handler))).await;
    let mut options = ClientOptions::new(&url);
    options.api_key = Some("nx_shared_conflict_test".to_string());
    // Two clients with the same credential share `SharedReads` and keep separate `Etags`.
    let reader = Client::new(options.clone());
    let peer = Client::new(options);
    let peer_conflict = async {
        captured.notified().await;
        *state.lock().expect("state") = (
            2,
            json!({ "artifacts.external.domains": { "allow": ["acme.com"], "deny": ["blocked.example"] } }),
        );
        let stale = [("if-match".to_string(), etag(1))];
        let conflict = peer
            .exchange(
                nexus_client::Method::PUT,
                PATH,
                &stale,
                Some(bytes::Bytes::from_static(b"{}")),
            )
            .await
            .expect("peer edit");
        assert_eq!(conflict.status, 412);
        release.notify_one();
    };
    let (old, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(reader.get(PATH), peer_conflict)
    })
    .await
    .expect("peer 412 finishes while reader waits");
    let old = old.expect("delayed shared GET");
    assert_eq!(old["artifacts.external.domains"]["deny"], json!([]));

    // Editing `allow` from the delayed v1 snapshot keeps `deny: []`, matching `general.rs`.
    let stale_body = json!({
        "artifacts.external.domains": {
            "allow": ["acme.com", "example.org"],
            "deny": old["artifacts.external.domains"]["deny"],
        }
    });
    let error = reader
        .put(PATH, stale_body)
        .await
        .expect_err("stale edit based on delayed v1 must not silently overwrite deny");
    assert!(error.is_version_mismatch(), "{error:?}");
    let (version, current) = state.lock().expect("state").clone();
    assert_eq!(version, 2);
    assert_eq!(
        current["artifacts.external.domains"]["deny"],
        json!(["blocked.example"])
    );
    assert_eq!(
        *seen.lock().expect("seen requests"),
        vec![
            ("GET", None, 200),
            ("PUT", Some(etag(1)), 412),
            ("PUT", Some(etag(1)), 412),
        ]
    );
}
