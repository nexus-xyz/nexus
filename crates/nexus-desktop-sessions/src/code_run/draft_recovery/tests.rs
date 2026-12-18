use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_remote::machine::{Backoff, Status};
use nexus_workbench::api::PROTOCOL;
use nexus_workbench::event::Delta;
use nexus_workbench::provider::{LocalProviders, LocalProvidersOptIn};
use nexus_workbench::session_scope::SessionScope;

use super::LocalRunner;
use crate::code_run::{
    Config, GpuiSecrets, ServiceSink, Store, Workbench, draft_admission::LOCAL_DRAFT_TEST, fixture_host,
};
use crate::machines::tests::{Fake, FakeLink, thread, until};
use crate::stream::{self, DraftStore};
use nexus_remote::machine::Remote;
use serde_json::json;

const ACTIVE: &str = "t-service-stream-active";
const BACKGROUND: &str = "t-service-stream-background";
const LOCAL: &str = "t-service-stream-local";
const FOREIGN: &str = "t-service-stream-foreign";
const IDLE: &str = "t-service-stream-idle";
const NEXT_SCOPE: &str = "t-service-stream-next-scope";
const FIRST_SCOPE: &str = "gateway|first";
const SECOND_SCOPE: &str = "gateway|second";

fn draft(thread: &str, text: &str, parent: Option<&str>) -> Delta {
    Delta {
        thread_id: thread.into(),
        id: "reply".into(),
        text: text.into(),
        parent: parent.map(str::to_string),
        offset: None,
    }
}

fn save_thread(data: &Path, id: &str, scope: &str) {
    let store = Store::open(&data.join(nexus_workbench::reader::STORE_FILE)).unwrap();
    let project = store.add_project(data, 1).unwrap();
    let mut summary = thread(id, "idle");
    summary["projectId"] = json!(project.id);
    store
        .insert_thread(&nexus_workbench::store::ThreadRecord {
            summary: serde_json::from_value(summary).unwrap(),
            native_id: format!("native-{id}"),
            native_started: false,
            scope: scope.into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .unwrap();
}

#[tokio::test]
async fn service_reconnect_recovers_active_and_background_drafts_without_reading_the_transcript() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let fake = Fake::new(PROTOCOL);
    let mut background = thread(BACKGROUND, "idle");
    background["inBackground"] = json!(true);
    {
        let mut service = fake.host.lock().unwrap();
        service.threads = vec![thread(IDLE, "idle"), thread(ACTIVE, "running"), background];
        service.recovery_holds = serde_json::from_value(json!([
            { "thread": LOCAL, "activity": "subagent" },
            { "thread": FOREIGN, "activity": "turn" }
        ]))
        .unwrap();
    }
    for id in [IDLE, ACTIVE, BACKGROUND, LOCAL, FOREIGN] {
        fake.push_event(id, json!({ "kind": "read", "seq": 1 }));
        fake.host.lock().unwrap().reply_drafts.insert(
            id.into(),
            json!(draft(id, "Before disconnect", (id == BACKGROUND).then_some("child"))),
        );
    }

    let data = tempfile::tempdir().unwrap();
    for id in [ACTIVE, BACKGROUND, IDLE] {
        save_thread(data.path(), id, FIRST_SCOPE);
    }
    save_thread(data.path(), NEXT_SCOPE, SECOND_SCOPE);
    save_thread(data.path(), LOCAL, SessionScope::local_text());
    save_thread(data.path(), FOREIGN, "gateway|foreign");
    let mut host = fixture_host(Arc::new(|| None));
    host.data = data.path().to_path_buf();
    host.local_providers_opt_in = LocalProvidersOptIn::Enabled(LocalProviders {
        keys: Arc::new(nexus_desktop_core::provider_keys::OsProviderKeys),
    });
    host.swap_draft_scope(FIRST_SCOPE);
    let (events, mut receiver) = futures::channel::mpsc::unbounded();
    host.events = Mutex::new(events);
    let host = Arc::new(host);
    let runtime = tokio::runtime::Handle::current();
    host.start_draft_admission(&runtime);
    let workbench = Workbench::new(Store::in_memory().unwrap(), host.clone(), Config::default()).unwrap();
    let sink = Arc::new(ServiceSink {
        host,
        status: Arc::new(Mutex::new(Status::Connecting { attempt: 1 })),
        secrets: GpuiSecrets::new(workbench, runtime.clone(), data.path().join("secrets"), Arc::new(|| {})),
        runtime,
        remote: Default::default(),
        browser: Arc::new(|_| panic!("unexpected browser call")),
        ended: Arc::default(),
    });
    let remote = Remote::start(
        Arc::new(FakeLink(fake.clone())),
        sink.clone(),
        Backoff {
            first: Duration::from_millis(10),
            max: Duration::from_millis(50),
            healthy: Duration::from_secs(60),
        },
    );
    sink.attach(remote.clone());
    let child = || stream::agent_texts(&DraftStore::Local, BACKGROUND, ["child"]);
    until("initial service drafts", || {
        stream::text(&DraftStore::Local, ACTIVE).as_deref() == Some("Before disconnect")
            && stream::text(&DraftStore::Local, LOCAL).as_deref() == Some("Before disconnect")
            && !child().is_empty()
    })
    .await;
    assert!(!remote.holds(ACTIVE) && !remote.holds(BACKGROUND));
    assert_eq!(stream::text(&DraftStore::Local, IDLE), None);
    assert_eq!(stream::text(&DraftStore::Local, FOREIGN), None);
    while receiver.try_recv().is_ok() {}

    fake.up.store(false, Ordering::SeqCst);
    remote.reconnect();
    until("disconnected service drafts to clear", || {
        stream::text(&DraftStore::Local, ACTIVE).is_none()
            && stream::text(&DraftStore::Local, LOCAL).is_none()
            && child().is_empty()
    })
    .await;
    // A non-stream status notification also arrives. Wait for the draft redraw itself.
    tokio::time::timeout(Duration::from_secs(5), async {
        use futures::StreamExt as _;
        while let Some(event) = receiver.next().await {
            if matches!(event, crate::code_run::CodeEvent::Streamed) {
                return;
            }
        }
        panic!("the service event channel closed");
    })
    .await
    .expect("the cleared drafts redraw");

    {
        let mut host = fake.host.lock().unwrap();
        host.reply_drafts
            .insert(ACTIVE.into(), json!(draft(ACTIVE, "After reconnect", None)));
        host.reply_drafts
            .insert(LOCAL.into(), json!(draft(LOCAL, "Local after reconnect", None)));
        host.reply_drafts.insert(
            BACKGROUND.into(),
            json!(draft(BACKGROUND, "Child after reconnect", Some("child"))),
        );
    }
    fake.up.store(true, Ordering::SeqCst);
    remote.reconnect();
    until("full replies after reconnect", || {
        stream::text(&DraftStore::Local, ACTIVE).as_deref() == Some("After reconnect")
            && stream::text(&DraftStore::Local, LOCAL).as_deref() == Some("Local after reconnect")
            && child() == [(String::from("child"), String::from("Child after reconnect"))]
    })
    .await;
    assert_eq!(
        fake.host.lock().unwrap().reply_refreshes,
        [ACTIVE, BACKGROUND, LOCAL, ACTIVE, BACKGROUND, LOCAL]
    );
    assert!(!remote.holds(ACTIVE) && !remote.holds(BACKGROUND));

    let old_scope = crate::code_run::source_guard(&sink.host);
    assert!(sink.host.swap_draft_scope(SECOND_SCOPE));
    assert!(
        remote
            .refresh_reply_if_current(ACTIVE, old_scope.as_ref())
            .await
            .is_err()
    );
    // The first push is outside the active scope, even though it uses the current connection.
    fake.push("wb:delta", json!(draft(ACTIVE, "Delayed first scope reply", None)));
    {
        let mut host = fake.host.lock().unwrap();
        host.threads.push(thread(NEXT_SCOPE, "running"));
        host.reply_drafts
            .insert(NEXT_SCOPE.into(), json!(draft(NEXT_SCOPE, "Current scope reply", None)));
    }
    LocalRunner::Service {
        remote: remote.clone(),
        generation: sink.host.service_draft_generation(),
    }
    .seed(&sink.host, &sink.runtime, sink.host.draft_scope_generation());
    until("current scope reply", || {
        stream::text(&DraftStore::Local, NEXT_SCOPE).as_deref() == Some("Current scope reply")
    })
    .await;
    assert_eq!(stream::text(&DraftStore::Local, ACTIVE), None);
    assert!(child().is_empty());
    assert_eq!(
        fake.host.lock().unwrap().reply_refreshes,
        [ACTIVE, BACKGROUND, LOCAL, ACTIVE, BACKGROUND, LOCAL, LOCAL, NEXT_SCOPE]
    );
    assert!(!remote.holds(ACTIVE));
    remote
        .call("wb_thread_page", json!({ "threadId": ACTIVE, "limit": 1 }))
        .await
        .expect("a normal latest page");
    assert!(remote.holds(ACTIVE));
    remote.close();
}
