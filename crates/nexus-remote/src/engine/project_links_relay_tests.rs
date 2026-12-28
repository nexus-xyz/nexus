//! A project links write sent to the background service asks for its token under the service's store lock (#2427).
use super::interrupt_tests::{Connected, HeldLink, IsolatedHost};
use super::*;
use crate::machine::Backoff;
use futures::{SinkExt, StreamExt};
use nexus_workbench::api::{Answer, PROTOCOL, Reply, Request};
use nexus_workbench::{Config, project_links::ProjectLink, store::Store};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{Notify, mpsc};
use tokio_tungstenite::tungstenite::Message;

fn link() -> Vec<ProjectLink> {
    vec![ProjectLink {
        gateway_project_id: "g1".into(),
        repo_key: "github.com/acme/web".into(),
        local_project_id: "p1".into(),
        manual: true,
        linked_at: 1,
        rev: 1,
    }]
}

fn workbench() -> Workbench {
    Workbench::new(
        Store::in_memory().expect("in-memory store"),
        Arc::new(IsolatedHost),
        Config::default(),
    )
    .expect("a workbench")
}

/// The service's side of the connection: its API answers each call on its own task, as `nexus-host` does, and each
/// call's name is recorded.
async fn serve(stream: tokio::io::DuplexStream, api: Arc<Api>, calls: Arc<Mutex<Vec<String>>>, called: Arc<Notify>) {
    let mut socket = tokio_tungstenite::accept_async(stream)
        .await
        .expect("WebSocket upgrade");
    socket.next().await.expect("client hello").expect("hello frame");
    let hello = json!({"hello": {
        "version": "fixture", "protocol": PROTOCOL, "machine": "isolated-service", "org": null, "features": []
    }});
    socket.send(Message::text(hello.to_string())).await.expect("host hello");
    let (replies, mut answered) = mpsc::unbounded_channel::<Reply>();
    loop {
        tokio::select! {
            frame = socket.next() => {
                let Some(Ok(frame)) = frame else { return };
                if !frame.is_text() {
                    continue;
                }
                let request: Request = serde_json::from_str(frame.to_text().expect("text")).expect("a request");
                calls.lock().expect("calls").push(request.call.clone());
                called.notify_one();
                let (api, replies) = (api.clone(), replies.clone());
                nexus_task::spawn(async move {
                    let answer = match api.call(&request.call, request.args).await {
                        Ok(value) => Answer::Ok(value),
                        Err(error) => Answer::Error(error),
                    };
                    let _ = replies.send(Reply { id: request.id, answer });
                });
            }
            Some(reply) = answered.recv() => {
                let reply = serde_json::to_string(&reply).expect("a reply");
                if socket.send(Message::text(reply)).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Waits until the service received `call`, for a few seconds at most.
async fn received(calls: &Mutex<Vec<String>>, called: &Notify, call: &str) -> bool {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !calls.lock().expect("calls").iter().any(|seen| seen == call) {
            called.notified().await;
        }
    })
    .await
    .is_ok()
}

/// The window leaves the account while its write waits for the service's store (another write holds it): the write,
/// already sent, writes nothing. A write whose window stays goes through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relayed_links_write_whose_window_leaves_while_the_service_store_is_busy_writes_nothing() {
    let (client, server) = tokio::io::duplex(64 * 1024);
    let held_link = Arc::new(HeldLink {
        stream: Mutex::new(Some(client)),
        opened: Notify::new(),
        release: Notify::new(),
    });
    held_link.release.notify_one();
    let connected = Arc::new(Connected::default());
    let service = workbench();
    let (calls, called) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Notify::new()));
    let host = nexus_task::spawn(serve(
        server,
        Arc::new(Api::new(service.clone(), Arc::new(IsolatedHost))),
        calls.clone(),
        called.clone(),
    ));
    let remote = Remote::start_manual(held_link.clone(), connected.clone(), Backoff::default());
    tokio::time::timeout(Duration::from_secs(3), connected.0.notified())
        .await
        .expect("the service connected");
    let engine = Engine::service(Arc::new(Api::new(workbench(), Arc::new(IsolatedHost))), remote.clone());

    let here = Arc::new(AtomicBool::new(true));
    let valid = {
        let here = here.clone();
        Arc::new(move || here.load(Ordering::SeqCst))
    };
    let held = service.store_held();
    let write = engine.project_links_set("https://gw.test".into(), link(), Vec::new(), valid);
    let leave = async {
        assert!(
            received(&calls, &called, "wb_project_links_set").await,
            "the write reached the service"
        );
        // The write waits for the service's store meanwhile; a slow worker only makes the test pass without the wait.
        tokio::time::sleep(Duration::from_millis(200)).await;
        here.store(false, Ordering::SeqCst);
        received(&calls, &called, "wb_project_links_revoke").await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        drop(held);
    };
    let (written, ()) = tokio::join!(write, leave);
    assert!(written.is_err(), "the write ran after its window left");
    assert!(
        service
            .store_held()
            .project_links("https://gw.test")
            .expect("links")
            .is_empty(),
        "the service wrote the links of a window that left"
    );

    let written = engine
        .project_links_set("https://gw.test".into(), link(), Vec::new(), Arc::new(|| true))
        .await;
    assert_eq!(written, Ok(()), "a write whose window stays goes through");
    assert_eq!(
        service
            .store_held()
            .project_links("https://gw.test")
            .expect("links")
            .len(),
        1
    );
    remote.close();
    host.abort();
}
