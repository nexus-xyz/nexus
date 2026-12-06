//! The device link's run side over a real workbench: a run attaches to its computer's link host, which hands it a
//! phone's `command` and `watch` for its thread. The command runs once through the control loop's checks; the watch
//! sends the control state and the session's events.
#![cfg(unix)]

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_link::local::Hub;
use nexus_link::message::{Command, Message, Watch};
use nexus_workbench::Result;
use nexus_workbench::session_sync::control::Action;
use nexus_workbench::session_sync::control_loop::Performer;
use nexus_workbench::session_sync::{Backend, Batch, ContentKey, ContentPolicy, Identity, Policy};
use support::*;

struct Phone {
    identity: Identity,
    heads: Mutex<std::collections::HashMap<String, u64>>,
}

struct Key;
impl ContentKey for Key {
    fn epoch(&self) -> u64 {
        0
    }
    fn seal(&self, _: &str, _: u64, plaintext: &[u8]) -> Result<Vec<u8>> {
        Ok(plaintext.to_vec())
    }
}

impl Backend for Phone {
    fn identity(&self) -> &Identity {
        &self.identity
    }
    fn allow_local_cache(&self) -> bool {
        true
    }
    fn policy(&self) -> BoxFuture<'_, Result<Policy>> {
        Box::pin(async {
            Ok(Policy {
                content: ContentPolicy::UserOnly,
            })
        })
    }
    fn head(&self, thread: &str) -> BoxFuture<'_, Result<Option<u64>>> {
        let head = self.heads.lock().expect("heads").get(thread).copied();
        Box::pin(async move { Ok(head) })
    }
    fn key(&self, _: &str, _: Option<u64>, _: ContentPolicy) -> BoxFuture<'_, Result<Arc<dyn ContentKey>>> {
        Box::pin(async { Ok(Arc::new(Key) as Arc<dyn ContentKey>) })
    }
    fn append(&self, batch: Batch) -> BoxFuture<'_, Result<u64>> {
        let last = batch.events.last().expect("events").seq;
        self.heads.lock().expect("heads").insert(batch.thread, last);
        Box::pin(async move { Ok(last) })
    }
    fn delete(&self, _: &str) -> BoxFuture<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn supports_control(&self) -> bool {
        true
    }
}

/// A run's agent: it counts what it is asked to do.
#[derive(Default)]
struct Agent {
    sent: AtomicUsize,
}

impl Performer for Agent {
    fn ready(&self) -> bool {
        true
    }
    fn perform<'a>(&'a self, _: &'a str, _: Option<i64>, action: Action) -> BoxFuture<'a, Result<()>> {
        if matches!(action, Action::Send { .. }) {
            self.sent.fetch_add(1, Ordering::SeqCst);
        }
        Box::pin(async { Ok(()) })
    }
}

async fn next(replies: &mut tokio::sync::mpsc::UnboundedReceiver<(u64, Message)>) -> Message {
    let (peer, message) = tokio::time::timeout(Duration::from_secs(10), replies.recv())
        .await
        .expect("an answer in time")
        .expect("the host is up");
    assert_eq!(peer, 7, "answers go back to the phone's link");
    message
}

async fn attached(hub: &Hub, thread: &str) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !hub.owns(thread) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the run attaches");
}

fn sync_id(backend: &Phone) -> String {
    backend
        .heads
        .lock()
        .expect("heads")
        .keys()
        .next()
        .expect("the thread is synced")
        .clone()
}

#[tokio::test]
async fn a_run_answers_its_threads_command_once_and_its_watch() {
    let s = setup("device-link-run", bounded());
    let backend = Arc::new(Phone {
        identity: Identity {
            scope: "gw|org".into(),
            user: "person-a".into(),
        },
        heads: Mutex::default(),
    });
    *s.host.sync.lock().expect("sync") = Some(backend.clone());
    let thread = root(&s, new_root(&s.project, "Hello")).await;
    assert!(s.workbench.sync_sessions_once().await.failures.is_empty());
    s.workbench.set_code_control(true).expect("enable");
    let sync = sync_id(&backend);

    // This test is the link host: it holds the lock and serves the socket.
    let dir = std::path::PathBuf::from("/tmp").join(format!("nxl-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let lock = nexus_link::local::try_lock(&dir).expect("lock").expect("held");
    let hub = Arc::new(Hub::default());
    let (stop_tx, stop) = tokio::sync::watch::channel(false);
    let (replied, mut replies) = tokio::sync::mpsc::unbounded_channel();
    let reply: Arc<dyn Fn(u64, Message) + Send + Sync> = Arc::new(move |peer, message| {
        let _ = replied.send((peer, message));
    });
    let serving = tokio::spawn({
        let (hub, dir, stop) = (hub.clone(), dir.clone(), stop.clone());
        async move { hub.serve(&dir, reply, stop).await }
    });
    let agent = Arc::new(Agent::default());
    let run = tokio::spawn({
        let (workbench, local, agent, dir, stop) = (
            s.workbench.clone(),
            thread.id.clone(),
            agent.clone(),
            dir.clone(),
            stop.clone(),
        );
        async move {
            workbench
                .run_thread_link(local, agent, dir.clone(), dir.join("computer.sqlite3"), stop)
                .await
        }
    });
    attached(&hub, &sync).await;

    let id = uuid::Uuid::new_v4().to_string();
    let command = Message::Command(Command {
        id: id.clone(),
        thread_id: sync.clone(),
        action: serde_json::json!({"kind": "send", "text": "from the phone"}),
    });
    assert!(hub.forward(&sync, 7, "dev_phone", command.clone()));
    let states = [next(&mut replies).await, next(&mut replies).await];
    let states: Vec<(String, String)> = states
        .iter()
        .map(|message| match message {
            Message::CommandState(state) => (state.id.clone(), state.state.clone()),
            other => panic!("a command state: {other:?}"),
        })
        .collect();
    assert_eq!(
        states,
        [(id.clone(), "claimed".into()), (id.clone(), "completed".into())]
    );
    assert_eq!(agent.sent.load(Ordering::SeqCst), 1);
    assert!(hub.forward(&sync, 7, "dev_phone", command));
    match next(&mut replies).await {
        Message::CommandState(state) => assert_eq!(
            (state.state.as_str(), state.reason.as_deref()),
            ("completed", None),
            "a repeat says how it ended"
        ),
        other => panic!("a command state: {other:?}"),
    }
    assert_eq!(agent.sent.load(Ordering::SeqCst), 1, "and runs nothing again");

    let watch = Message::Watch(Watch {
        thread_id: sync.clone(),
        after: None,
    });
    assert!(hub.forward(&sync, 7, "dev_phone", watch));
    let mut control = None;
    let mut events = Vec::new();
    while control.is_none() || events.is_empty() {
        match next(&mut replies).await {
            Message::Control(state) => control = Some(state),
            Message::Events(batch) => events.extend(batch.events),
            Message::Thread(_) => {}
            other => panic!("a watch's message: {other:?}"),
        }
    }
    let control = control.expect("control");
    assert!(control.enabled, "{control:?}");
    assert_eq!(events[0]["seq"], 0, "numbered as the history numbers them");
    assert!(events[0]["event_json"].is_string());

    let _ = stop_tx.send(true);
    let _ = run.await;
    let _ = serving.await;
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}
