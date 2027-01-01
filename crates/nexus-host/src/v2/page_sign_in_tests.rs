//! A command's page through an app that offers `signIn` (`crate::sign_in_browser`): the session's prompt, the tab's
//! callback, and the prompt's end, over the protocol as an app speaks it.

use std::time::Duration;

use nexus_protocol::conformance::AsyncTarget as _;
use nexus_protocol::turns::PromptKind;
use nexus_workbench::browser_routing::sign_in::{Caller, Link};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

use super::conformance_tests::Host;
use super::ui_tests::comes;
use super::watch_tests::made;
use crate::sign_in_browser::flow::{Pages, finish, open_for};

/// A host with session `a`, and an app that offers `signIn`.
async fn with_app() -> Host {
    let mut host = made(&["a"], json!({})).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": ["signIn"]}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    host
}

/// The next `uiRequest`'s payload.
async fn asked(host: &mut Host) -> Value {
    let asked = comes(host).await;
    assert_eq!(asked["event"], "uiRequest", "{asked}");
    asked["payload"].clone()
}

fn open_prompts(host: &Host) -> Vec<nexus_protocol::turns::OpenPrompt> {
    host.server.api.workbench().open_prompts("a").expect("the prompts")
}

/// A CLI that waits for its callback: its port, and the first line of the request it gets.
async fn cli() -> (u16, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let got = nexus_task::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("the callback");
        let mut buffer = vec![0; 4096];
        let read = stream.read(&mut buffer).await.expect("its request");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .expect("an answer");
        let text = String::from_utf8_lossy(&buffer[..read]);
        text.lines().next().unwrap_or_default().to_owned()
    });
    (port, got)
}

fn link(port: u16) -> Link {
    let url = format!("https://idp.example/auth?redirect_uri=http%3A%2F%2Flocalhost%3A{port}%2Fcb&state=s");
    Link::parse(&url).expect("a link")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_persons_page_is_a_prompt_whose_callback_reaches_the_command() {
    let mut host = with_app().await;
    let run = tempfile::tempdir().expect("a run folder");
    let (port, got) = cli().await;
    let server = host.server.clone();
    let pages = std::sync::Arc::new(Pages::start(run.path(), &server));
    let person = Caller::Person { thread: "a".into() };
    let waits = open_for(&server, &person, Some("gh"), link(port), &pages)
        .await
        .expect("it opens");
    let prompts = open_prompts(&host);
    let [prompt] = prompts.as_slice() else {
        panic!("one prompt: {prompts:?}");
    };
    assert_eq!(prompt.kind, PromptKind::Ui);
    assert!(prompt.summary.contains("`gh`"), "{prompt:?}");
    let finished = {
        let (server, pages) = (server.clone(), pages.clone());
        nexus_task::spawn(async move { finish(&server, &pages, waits).await })
    };

    let open = asked(&mut host).await;
    assert_eq!(
        (
            open["session"].clone(),
            open["feature"].clone(),
            open["command"].clone()
        ),
        (json!("a"), json!("signIn"), json!("open"))
    );
    assert_eq!(open["id"], json!(prompt.request_id));
    assert_eq!(open["args"]["site"], "idp.example");
    assert_eq!(open["args"]["callback"], json!({"port": port, "path": "/cb"}));
    let caught = json!({"caught": {"method": "GET", "url": format!("http://localhost:{port}/cb?code=c&state=s")}});
    host.send(json!({"id": 1, "call": "answerUiRequest", "args": {"request": open["id"], "answer": caught}}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));

    tokio::time::timeout(Duration::from_secs(10), finished)
        .await
        .expect("done")
        .expect("ended");
    assert_eq!(got.await.expect("the CLI"), "GET /cb?code=c&state=s HTTP/1.1");
    assert!(open_prompts(&host).is_empty());
    let noted = std::fs::read_to_string(run.path().join("sign-in-pages.json")).expect("the note");
    assert_eq!(noted, "[]");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_no_to_the_prompt_closes_the_page() {
    let mut host = with_app().await;
    let run = tempfile::tempdir().expect("a run folder");
    let server = host.server.clone();
    let pages = std::sync::Arc::new(Pages::start(run.path(), &server));
    let person = Caller::Person { thread: "a".into() };
    let waits = open_for(&server, &person, None, link(9), &pages)
        .await
        .expect("it opens");
    let finished = {
        let (server, pages) = (server.clone(), pages.clone());
        nexus_task::spawn(async move { finish(&server, &pages, waits).await })
    };
    let open = asked(&mut host).await;
    let args = json!({"session": "a", "requestId": open["id"], "decision": "deny", "idempotencyKey": "k"});
    host.send(json!({"id": 1, "call": "answerSessionPrompt", "args": args}))
        .await;
    assert_eq!(comes(&mut host).await["ok"], json!({}));
    tokio::time::timeout(Duration::from_secs(10), finished)
        .await
        .expect("done")
        .expect("ended");
    assert!(open_prompts(&host).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_that_a_stop_left_open_closes_at_the_next_start() {
    let host = with_app().await;
    let run = tempfile::tempdir().expect("a run folder");
    let server = host.server.clone();
    let person = Caller::Person { thread: "a".into() };
    let pages = Pages::start(run.path(), &server);
    // The host stops while the page waits: nothing finishes it.
    let waits = open_for(&server, &person, None, link(9), &pages)
        .await
        .expect("it opens");
    std::mem::forget(waits);
    assert_eq!(open_prompts(&host).len(), 1);

    let _next = Pages::start(run.path(), &server);
    assert!(open_prompts(&host).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_opens_for_a_command_of_no_known_session() {
    let host = with_app().await;
    let run = tempfile::tempdir().expect("a run folder");
    let pages = Pages::start(run.path(), &host.server);
    let link = Link::parse("https://idp.example/").expect("a link");
    let error = open_for(&host.server, &Caller::Unknown, None, link, &pages)
        .await
        .err()
        .expect("no session");
    assert!(error.contains("which session"), "{error}");
    assert!(open_prompts(&host).is_empty());
}
