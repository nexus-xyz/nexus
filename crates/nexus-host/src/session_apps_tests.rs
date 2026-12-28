use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use tokio::sync::broadcast;

use super::*;
use crate::app_relay::AppRelay;
use crate::memory_queue::MemoryQueue;
use crate::server::Hub;

/// What the app with shared memory off answers a write (`cloud_memory::MEMORY_OFF` in the app).
const MEMORY_OFF: &str = "The note was not saved: shared memory is off on the person's computer.";

fn relay(hub: &Hub, root: &Path) -> Arc<AppRelay> {
    let relay = AppRelay::bind(hub.clone(), Arc::new(|| ("gw|acme".into(), "me".into()))).expect("bind");
    let session = |thread: &str| Some(("codex".to_string(), PathBuf::from(format!("/nowhere/{thread}"))));
    relay.keep_memory(Arc::new(MemoryQueue::new(
        root.join("memory-queue.json"),
        root.join("memory-copy"),
        Arc::new(session),
    )));
    relay
}

/// A connected app, as the host's connection serves it: the pushes for every client and those for it alone. It
/// answers each call with its text, and counts them.
struct App {
    calls: Arc<AtomicUsize>,
    _here: crate::server::NamedApp,
}

impl App {
    fn connects(relay: &Arc<AppRelay>, hub: &Hub, id: &'static str, text: &'static str, error: bool) -> App {
        let (here, for_it) = hub.named_app(id);
        let calls = Arc::new(AtomicUsize::new(0));
        answer(relay, hub.subscribe(), Some, &calls, (text, error));
        answer(
            relay,
            for_it,
            move |(to, push): (Arc<str>, Arc<str>)| (&*to == id).then_some(push),
            &calls,
            (text, error),
        );
        App { calls, _here: here }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

/// Answers the calls among `pushes` that `mine` keeps, with `text` (an error when `error`).
fn answer<T: Clone + Send + 'static>(
    relay: &Arc<AppRelay>,
    mut pushes: broadcast::Receiver<T>,
    mine: impl Fn(T) -> Option<Arc<str>> + Send + 'static,
    calls: &Arc<AtomicUsize>,
    (text, error): (&'static str, bool),
) {
    let (relay, calls) = (relay.clone(), calls.clone());
    std::thread::spawn(move || {
        while let Ok(pushed) = pushes.blocking_recv() {
            let Some(pushed) = mine(pushed) else { continue };
            let pushed: Value = serde_json::from_str(&pushed).expect("json");
            if pushed["event"] != nexus_workbench::app_socket::CALL_EVENT {
                continue;
            }
            calls.fetch_add(1, Ordering::SeqCst);
            let call = &pushed["payload"];
            let result = json!({"content": [{"type": "text", "text": text}], "isError": error});
            let reply = json!({"jsonrpc": "2.0", "id": call["message"]["id"], "result": result});
            relay
                .answered(&json!({"id": call["id"], "reply": reply}))
                .expect("answered");
        }
    });
}

fn write(relay: &AppRelay, token: &str, text: &str) -> Value {
    nexus_workbench::memory::relay_write(&relay.address(), token, "remember", &json!({ "text": text }))
}

/// Two apps of the same person on one cloud machine; the other one has shared memory off. A write of a session that
/// the first app holds never reaches the other one: it waits while the first app is away, and goes to it once back.
#[test]
fn a_sessions_write_goes_only_to_the_app_that_holds_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let hub = Hub::new();
    let relay = relay(&hub, tmp.path());
    hub.session_apps.held("t1", "app-a");
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");

    // The other app, with memory off, is connected; the one that holds the session is not.
    let other = App::connects(&relay, &hub, "app-b", MEMORY_OFF, true);
    let kept = write(&relay, &token, "Waits");
    assert_ne!(kept["isError"], true, "{kept}");
    assert!(kept.to_string().contains("Kept on this machine"), "{kept}");

    // The app that holds the session comes back: its write goes to it.
    let holder = App::connects(&relay, &hub, "app-a", "{\"saved\": \"here\"}", false);
    let saved = write(&relay, &token, "Goes");
    assert_ne!(saved["isError"], true, "{saved}");
    assert!(saved.to_string().contains("here"), "{saved}");
    assert_eq!((holder.calls(), other.calls()), (1, 0));

    // The person starts a turn from the other app: it holds the session now, and the writes follow it.
    hub.session_apps.held("t1", "app-b");
    let refused = write(&relay, &token, "Follows");
    assert!(refused.to_string().contains("shared memory is off"), "{refused}");
    assert_eq!((holder.calls(), other.calls()), (1, 1));
}

/// The changes kept for an app go to that app alone. The others take those of the sessions no app holds.
#[test]
fn an_app_takes_only_its_own_sessions_changes() {
    let apps = SessionApps::default();
    apps.held("t1", "app-a");
    assert!(apps.takes(Some("app-a"), "t1"));
    assert!(!apps.takes(Some("app-b"), "t1"));
    assert!(!apps.takes(None, "t1"));
    assert!(apps.takes(Some("app-b"), "t2"));
    // The app that started the last turn holds it.
    apps.held("t1", "app-b");
    assert!(apps.takes(Some("app-b"), "t1"));
}

/// Which app holds a session outlives the host: a machine sleeps and wakes with its sessions.
#[test]
fn the_holder_outlives_a_restart() {
    let tmp = tempfile::tempdir().expect("a folder");
    let file = tmp.path().join("session-apps.json");
    let before = SessionApps::default();
    before.keep_in(file.clone());
    before.held("t1", "app-a");
    let after = SessionApps::default();
    after.keep_in(file);
    assert_eq!(after.of("t1").as_deref(), Some("app-a"));
}

#[test]
fn a_turn_the_person_starts_names_its_session() {
    let named = json!("t1");
    assert_eq!(held_session("wb_send", &named, &Value::Null).as_deref(), Some("t1"));
    let created = json!({"id": "t2"});
    assert_eq!(
        held_session("wb_thread_create", &Value::Null, &created).as_deref(),
        Some("t2")
    );
    assert_eq!(held_session("wb_send_as_session", &named, &Value::Null), None);
}
