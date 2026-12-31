//! A command's page through an app that offers `signIn` (`crate::sign_in_browser`): the tab, the callback, and how it
//! went, over the protocol as an app speaks it.

use std::sync::Arc;
use std::time::Duration;

use nexus_protocol::conformance::AsyncTarget as _;
use nexus_workbench::browser_routing::sign_in::{Caller, Link};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use super::conformance_tests::Host;
use super::ui_tests::comes;
use super::watch_tests::made;
use crate::sign_in_browser::flow::{open_for, relay};

/// A host with session `a`, and an app that offers `features`.
async fn with_app(features: Value) -> Host {
    let mut host = made(&["a"], json!({})).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": features}}))
        .await;
    assert!(comes(&mut host).await["hello"].is_object());
    host
}

/// The next `uiRequest`, answered with `answer`: its payload.
async fn answers(host: &mut Host, id: u64, answer: Value) -> Value {
    let asked = comes(host).await;
    assert_eq!(asked["event"], "uiRequest", "{asked}");
    let request = asked["payload"]["id"].clone();
    host.send(json!({"id": id, "call": "answerUiRequest", "args": {"request": request, "answer": answer}}))
        .await;
    assert_eq!(comes(host).await["ok"], json!({}));
    asked["payload"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_persons_sign_in_opens_and_its_callback_reaches_the_command() {
    let mut host = with_app(json!(["signIn"])).await;
    // The CLI that waits for its callback.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let cli = nexus_task::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("the callback");
        let mut buffer = vec![0; 4096];
        let read = stream.read(&mut buffer).await.expect("its request");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .expect("an answer");
        String::from_utf8_lossy(&buffer[..read])
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned()
    });
    let url = format!("https://idp.example/auth?redirect_uri=http%3A%2F%2Flocalhost%3A{port}%2Fcb&state=s");
    let link = Link::parse(&url).expect("a link");
    let server = host.server.clone();
    let caller = Caller::Person { thread: "a".into() };
    let opened = nexus_task::spawn(async move {
        let waiting = Arc::new(Semaphore::new(1));
        let waits = open_for(&server, &caller, None, &link, &waiting).await?;
        relay(&server, waits.expect("a callback to wait for")).await;
        Ok::<_, String>(())
    });

    let open = answers(&mut host, 1, json!({})).await;
    assert_eq!(
        (open["session"].clone(), open["command"].clone()),
        (json!("a"), json!("open"))
    );
    assert_eq!(open["args"]["url"], url);
    assert_eq!(open["args"]["site"], "idp.example");
    assert_eq!(open["args"]["callback"], json!({"port": port, "path": "/cb"}));
    let id = open["args"]["id"].clone();

    let caught = json!({"method": "GET", "url": format!("http://localhost:{port}/cb?code=c&state=s")});
    let callback = answers(&mut host, 2, caught).await;
    assert_eq!(
        (callback["command"].clone(), callback["args"].clone()),
        (json!("callback"), json!({"id": id}))
    );

    let result = answers(&mut host, 3, json!({})).await;
    assert_eq!(result["command"], "result");
    assert_eq!(result["args"], json!({"id": id, "status": 200}));
    tokio::time::timeout(Duration::from_secs(10), opened)
        .await
        .expect("done")
        .expect("ended")
        .expect("opened");
    assert_eq!(cli.await.expect("the CLI"), "GET /cb?code=c&state=s HTTP/1.1");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_opens_without_an_app_or_a_known_session() {
    let host = with_app(json!(["browser"])).await;
    let link = Link::parse("https://idp.example/").expect("a link");
    let waiting = Arc::new(Semaphore::new(1));
    let person = Caller::Person { thread: "a".into() };
    let error = open_for(&host.server, &person, None, &link, &waiting)
        .await
        .err()
        .expect("no app offers signIn");
    assert!(error.contains("No Nexus app"), "{error}");

    let host = with_app(json!(["signIn"])).await;
    let error = open_for(&host.server, &Caller::Unknown, None, &link, &waiting)
        .await
        .err()
        .expect("no session");
    assert!(error.contains("which session"), "{error}");
}
