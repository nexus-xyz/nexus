//! The waiting deletions against a stand-in Gateway: which are sent, as whom, how often, and what is kept.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use nexus_client::ClientOptions;
use serde_json::{Value, json};

use super::*;
use crate::store::Store;
use crate::{Config, Host, Launch, LaunchRequest, ProcessEnd};

const SCOPE: &str = "gw|acme";

struct SignedIn(Mutex<Option<Client>>);

impl Host for SignedIn {
    fn bots_gateway(&self) -> Option<Client> {
        self.0.lock().expect("client").clone()
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no process".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn emit(&self, _: crate::Emit) {}
    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        None
    }
    fn top_price(&self, _: &crate::event::Usage) -> Option<f64> {
        None
    }
}

struct Fixture {
    root: std::path::PathBuf,
    wb: Workbench,
    asked: Arc<Mutex<Vec<String>>>,
    offline: Arc<AtomicBool>,
    server: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    /// A computer signed in as `person`, whose Gateway answers a deletion with `answer(path)`.
    async fn new(person: &'static str, answer: fn(&str) -> (u16, Value)) -> Fixture {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let offline = Arc::new(AtomicBool::new(false));
        let (seen, down) = (asked.clone(), offline.clone());
        let (url, server) = crate::agent_launch::test_gateway::fake_gateway(move |path: &str, _: &str| {
            seen.lock().expect("asked").push(path.to_string());
            if down.load(SeqCst) {
                return None;
            }
            Some(match path {
                "/v1/auth/whoami" => (200, json!({"kind": "person", "userId": person})),
                path => answer(path),
            })
        })
        .await;
        let client = Client::new(ClientOptions {
            api_key: Some("nxs_token".into()),
            ..ClientOptions::new(&url)
        });
        let root = std::env::temp_dir().join(format!("nexus-deleted-copies-{}", uuid::Uuid::new_v4()));
        let wb = Workbench::new(
            Store::open(&root.join("test.sqlite3")).expect("store"),
            Arc::new(SignedIn(Mutex::new(Some(client)))),
            Config {
                scope: SCOPE.into(),
                shell: crate::process::Shell::sh(),
                ..Config::default()
            },
        )
        .expect("workbench");
        Fixture {
            root,
            wb,
            asked,
            offline,
            server,
        }
    }

    /// Writes to the store as the version that synced sessions did.
    fn old_build(&self, sql: &str) {
        rusqlite::Connection::open(self.root.join("test.sqlite3"))
            .expect("open")
            .execute_batch(sql)
            .expect("the old build's rows");
    }

    /// The paths asked since the last call, whoami left out.
    fn deletions(&self) -> Vec<String> {
        let mut asked = std::mem::take(&mut *self.asked.lock().expect("asked"));
        asked.retain(|path| path != "/v1/auth/whoami");
        asked.sort();
        asked
    }

    fn waiting(&self) -> usize {
        self.wb.store().deleted_copies(SCOPE).expect("reads").len()
    }

    fn thread(&self, id: &str) {
        let record = crate::store::test_record(id, SCOPE);
        self.wb.store().insert_thread(&record).expect("thread");
    }
}

const MARKER: &str = "insert into session_sync_deletions(sync_id,thread_id,scope,owner,last_attempt)
    values('sync-1','gone','gw|acme','ada',5);";

fn deleted(_: &str) -> (u16, Value) {
    (200, json!({}))
}

#[tokio::test]
async fn a_deletion_the_old_build_left_goes_out_once_and_is_cleared() {
    let f = Fixture::new("ada", deleted).await;
    f.old_build(MARKER);
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    assert_eq!(f.deletions(), ["/v1/threads/sync-1"]);
    assert_eq!(f.waiting(), 0);
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    assert!(
        f.asked.lock().expect("asked").is_empty(),
        "nothing waits: nothing is asked"
    );
}

#[tokio::test]
async fn a_served_copy_goes_only_once_its_session_is_gone_from_this_computer() {
    let f = Fixture::new("ada", |_| {
        (404, json!({"error": {"code": "session_not_found", "message": "gone"}}))
    })
    .await;
    f.thread("here");
    f.old_build(
        "insert into session_server_sessions(scope,owner,sync_id,local,server_id) values
           ('gw|acme','ada','s1','here','kept'), ('gw|acme','ada','s2','gone','served');
         insert into session_server_old_copies(scope,owner,server_id) values('gw|acme','ada','old');",
    );
    let computer = f.wb.store().computer_id().expect("computer");
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing, "404 is gone");
    assert_eq!(
        f.deletions(),
        [
            format!("/v1/computers/{computer}/sessions/old"),
            format!("/v1/computers/{computer}/sessions/served")
        ]
    );
    let ada = crate::session_sync::Identity {
        scope: SCOPE.into(),
        user: "ada".into(),
    };
    let kept = f.wb.store().kept(&ada).expect("kept");
    assert_eq!(kept.len(), 1, "the session still here keeps its row");
}

#[tokio::test]
async fn a_delete_here_sends_the_deletion_at_once() {
    let f = Fixture::new("ada", deleted).await;
    f.thread("t");
    f.old_build(
        "insert into session_sync_threads(thread_id,scope,owner,sync_id) values('t','gw|acme','ada','sync-t');",
    );
    let wb = f.wb.clone();
    let runs = nexus_task::spawn(async move { wb.delete_copies_until_shutdown().await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(f.deletions().is_empty(), "the session is still here");
    f.wb.delete_thread("t").await.expect("delete");
    tokio::time::timeout(Duration::from_secs(5), async {
        while f.waiting() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("sent without waiting for the next check");
    assert_eq!(f.deletions(), ["/v1/threads/sync-t"]);
    f.wb.shutdown().await;
    runs.await.expect("ends with the workbench");
}

#[tokio::test]
async fn offline_it_waits_longer_each_time_and_keeps_the_deletion() {
    let f = Fixture::new("ada", deleted).await;
    f.old_build(MARKER);
    f.offline.store(true, SeqCst);
    let wb = f.wb.clone();
    let runs = nexus_task::spawn(async move { wb.delete_copies_until_shutdown().await });
    tokio::time::sleep(Duration::from_secs(3)).await;
    // One pass: a single read, which the client itself sends at most three times.
    let asked = f.asked.lock().expect("asked").len();
    assert!((1..=3).contains(&asked), "asked {asked} times in 3 s");
    assert_eq!(f.waiting(), 1);
    runs.abort();
    let waits: Vec<u64> = (0..12).map(|failures| wait_after(failures).as_secs()).collect();
    assert_eq!(waits, [5, 10, 20, 40, 80, 160, 320, 640, 900, 900, 900, 900]);

    f.offline.store(false, SeqCst);
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    assert_eq!(f.waiting(), 0);
}

#[tokio::test]
async fn another_persons_deletion_is_never_sent_and_waits_for_them() {
    let f = Fixture::new("bob", deleted).await;
    f.old_build(MARKER);
    f.old_build(
        "insert into session_sync_deletions(sync_id,thread_id,scope,owner,last_attempt)
           values('elsewhere','x','gw|other','bob',0);",
    );
    assert_eq!(f.wb.delete_copies_once().await, Left::Waiting);
    assert!(f.deletions().is_empty(), "neither Ada's, nor another organization's");
    assert_eq!(f.waiting(), 1);
}

#[tokio::test]
async fn a_gateway_that_does_not_take_the_deletion_yet_keeps_it_waiting() {
    // As Gateway answers a served copy's deletion without a device proof, before its update.
    let f = Fixture::new("ada", |path| {
        if path.starts_with("/v1/computers/") {
            (
                400,
                json!({"error": {"code": "link_proof_required", "message": "missing"}}),
            )
        } else {
            (200, json!({}))
        }
    })
    .await;
    f.old_build(MARKER);
    f.old_build(
        "insert into session_server_sessions(scope,owner,sync_id,local,server_id)
           values('gw|acme','ada','s2','gone','served');",
    );
    assert_eq!(f.wb.delete_copies_once().await, Left::Waiting);
    assert_eq!(f.deletions().len(), 2, "one refusal does not hold back the others");
    assert_eq!(f.waiting(), 1);
}
