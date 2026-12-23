use super::*;
use crate::server::tests::local_service;
use nexus_workbench::store::{Store, ThreadRecord};
use nexus_workbench::{Config, Workbench};
use serde_json::json;

const SESSION: &str = "thr_pulls";
const PULL: &str = "https://github.com/example/repo/pull/42";
/// An open pull request, as `gh pr view` prints it.
const OPEN: &str = r#"printf '%s' '{"number":42,"title":"Sample","url":"https://github.com/example/repo/pull/42","state":"OPEN","isDraft":false,"statusCheckRollup":[]}'"#;

/// The app's settings, kept in memory.
struct Kept(Mutex<Settings>);

impl WatchSettings for Kept {
    fn load(&self) -> Settings {
        lock(&self.0).clone()
    }

    fn update(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<Settings, String> {
        let mut settings = lock(&self.0);
        change(&mut settings);
        Ok(settings.clone())
    }
}

/// The service's watch over one idle session in a shared folder, with a stand-in `gh` that runs `script`.
struct Fixture {
    pulls: Arc<PullRequests>,
    hub: Hub,
    settings: Arc<Kept>,
    calls: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new(script: &str) -> Fixture {
        let dir = tempfile::tempdir().expect("folder");
        let calls = dir.path().join("calls");
        let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\n{script}\n", calls.display());
        nexus_workbench::process::write_fake_script(&dir.path().join("gh"), &script);
        let store = Store::in_memory().expect("store");
        let now = nexus_workbench::now_ms();
        let project = store.add_project(dir.path(), now).expect("project");
        let summary = serde_json::from_value(json!({
            "id": SESSION, "projectId": project.id, "title": "Docs", "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": now, "updatedAt": now, "archived": false,
        }))
        .expect("a session");
        store
            .insert_thread(&ThreadRecord {
                summary,
                native_id: "native".into(),
                native_started: false,
                scope: String::new(),
                fork_from: None,
                seed: None,
                automatic_title: false,
                delivered_seq: 0,
                halt: None,
            })
            .expect("saved");
        let server = local_service(true);
        let host = server.local.clone().expect("the app's service");
        let workbench = Workbench::new(store, host, Config::default()).expect("workbench");
        let hub = Hub::new();
        let settings = Arc::new(Kept(Mutex::new(Settings {
            watch_pull_requests: Some(true),
            ..Settings::default()
        })));
        let path = dir.path().to_string_lossy().into_owned();
        let pulls = PullRequests::start(workbench, hub.clone(), settings.clone(), move || {
            format!("{path}:/usr/bin:/bin")
        });
        Fixture {
            pulls,
            hub,
            settings,
            calls,
            _dir: dir,
        }
    }

    /// A pull request tool's call, off the runtime as the socket makes it.
    async fn tool(&self, name: &str) -> Option<Value> {
        let pulls = self.pulls.clone();
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": {"url": PULL}}});
        nexus_task::spawn_blocking(move || pulls.answer(SESSION, &message))
            .await
            .expect("the call")
    }

    fn reads(&self) -> usize {
        std::fs::read_to_string(&self.calls).unwrap_or_default().lines().count()
    }

    async fn until(&self, what: &str, holds: impl Fn(&Fixture) -> bool) {
        tokio::time::timeout(Duration::from_secs(20), async {
            while !holds(self) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("never: {what}"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_arms_a_watch_with_no_app_and_the_service_stays_up_for_it() {
    let service = Fixture::new(OPEN);
    service.until("a watch", |service| service.pulls.now().is_some()).await;
    assert!(!service.pulls.armed(), "nobody asked for one yet");

    let answer = service.tool("watch_pull_request").await.expect("the service answers");
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    assert!(service.pulls.armed());
    assert!(
        service.settings.load().pull_request_wakes[SESSION].agent,
        "saved where the app reads it"
    );

    service.tool("unwatch_pull_request").await.expect("the service answers");
    assert!(!service.pulls.armed());
}

/// The app that connects runs the watch, so the service's must be over: two watches tell the same news twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connected_app_ends_its_watch_and_a_new_one_starts_when_it_leaves() {
    let service = Fixture::new(OPEN);
    service.until("a watch", |service| service.pulls.now().is_some()).await;
    service.tool("watch_pull_request").await.expect("the service answers");
    let first = service.pulls.now().expect("on");

    let app = service.hub.app_joined();
    assert!(first.workbench().is_none(), "at once: it changes no session");
    assert!(first.update_settings(|_| {}).is_err(), "nor the settings");
    assert!(service.tool("watch_pull_request").await.is_none(), "the app answers");
    assert!(!service.pulls.armed());
    service.until("over", |_| first.shift.over.load(Ordering::SeqCst)).await;

    // The next watch reads the pull request again. The first one stays over.
    let read = service.reads();
    drop(app);
    service.until("a new watch", |service| service.pulls.armed()).await;
    service.until("its baseline", |service| service.reads() > read).await;
    assert!(first.workbench().is_none());

    service.pulls.stop();
    assert!(service.pulls.now().is_none());
}

#[tokio::test]
async fn a_connected_client_that_is_no_app_leaves_the_watch_on() {
    let service = Fixture::new(OPEN);
    service.until("a watch", |service| service.pulls.now().is_some()).await;
    let _cli = service.hub.subscribe();
    assert_eq!(service.hub.clients(), 1);
    assert!(service.pulls.now().is_some());
}
