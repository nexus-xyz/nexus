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

struct SignedIn {
    client: Mutex<Option<Client>>,
    /// Session sync, once a test turns it on.
    sync: Mutex<Option<Arc<dyn crate::session_sync::Backend>>>,
}

impl Host for SignedIn {
    fn session_sync(&self) -> Option<Arc<dyn crate::session_sync::Backend>> {
        self.sync.lock().expect("sync").clone()
    }
    fn session_choice_identity(&self) -> Option<String> {
        let client = self.client.lock().expect("client").clone()?;
        client
            .options()
            .api_key
            .as_deref()
            .map(crate::session_choice::sign_in_identity)
    }
    fn bots_gateway(&self) -> Option<Client> {
        self.client.lock().expect("client").clone()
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

fn client(url: &str, token: &str) -> Client {
    Client::new(ClientOptions {
        api_key: Some(token.into()),
        ..ClientOptions::new(url)
    })
}

/// The app, on the store in `root`.
fn open(root: &std::path::Path, host: &Arc<SignedIn>) -> Workbench {
    Workbench::new(
        Store::open(&root.join("test.sqlite3")).expect("store"),
        host.clone(),
        Config {
            scope: SCOPE.into(),
            shell: crate::process::Shell::sh(),
            ..Config::default()
        },
    )
    .expect("workbench")
}

struct Fixture {
    root: std::path::PathBuf,
    wb: Workbench,
    host: Arc<SignedIn>,
    url: String,
    /// Whose the sign-in is, as Gateway answers.
    person: Arc<Mutex<&'static str>>,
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
        let person = Arc::new(Mutex::new(person));
        let (seen, down, who) = (asked.clone(), offline.clone(), person.clone());
        let (url, server) = crate::agent_launch::test_gateway::fake_gateway(move |path: &str, _: &str| {
            seen.lock().expect("asked").push(path.to_string());
            if down.load(SeqCst) {
                return None;
            }
            Some(match path {
                "/v1/auth/whoami" => (200, json!({"kind": "person", "userId": *who.lock().expect("person")})),
                path => answer(path),
            })
        })
        .await;
        let host = Arc::new(SignedIn {
            client: Mutex::new(Some(client(&url, "nxs_token"))),
            sync: Mutex::new(None),
        });
        let root = std::env::temp_dir().join(format!("nexus-deleted-copies-{}", uuid::Uuid::new_v4()));
        let wb = open(&root, &host);
        Fixture {
            root,
            wb,
            host,
            url,
            person,
            asked,
            offline,
            server,
        }
    }

    /// Signs in anew: `person`, with a new token.
    fn sign_in(&self, person: &'static str, token: &str) {
        *self.person.lock().expect("person") = person;
        *self.host.client.lock().expect("client") = Some(client(&self.url, token));
    }

    /// Whether another session of the signed-in person may reach the stopped session `id`.
    fn reaches(&self, id: &str) -> bool {
        self.wb.peer_owned(id).expect("reads")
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

/// A computer Ada used: `synced` is a session an earlier version stored in Gateway for her, `ran` one whose last run
/// was under her sign-in, and `unknown` one with neither.
async fn adas_computer() -> Fixture {
    let f = Fixture::new("ada", deleted).await;
    for id in ["synced", "ran", "unknown"] {
        f.thread(id);
    }
    f.old_build(
        "insert into session_sync_threads(thread_id,scope,owner,sync_id) values('synced','gw|acme','ada','sync-s');",
    );
    let first = crate::session_choice::sign_in_identity("nxs_token");
    f.wb.store().set_owner_identity("ran", &first).expect("ran");
    f.wb.delete_copies_once().await;
    f
}

#[tokio::test]
async fn a_stopped_session_stays_reachable_after_the_same_person_signs_in_again() {
    let f = adas_computer().await;
    assert!(f.reaches("synced") && f.reaches("ran"));
    f.sign_in("ada", "nxs_second");
    assert!(
        !f.reaches("synced") && !f.reaches("ran"),
        "not before Gateway said whose it is"
    );
    let wb = f.wb.clone();
    let runs = nexus_task::spawn(async move { wb.delete_copies_until_shutdown().await });
    tokio::time::timeout(Duration::from_secs(5), async {
        while !f.reaches("synced") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the pass learns the new sign-in at start");
    assert!(f.reaches("ran"));
    assert!(!f.reaches("unknown"), "a session with no person stays unreachable");

    // Again while the app runs: the host says so (`refresh_scope_context`), and it does not wait for the next check.
    f.sign_in("ada", "nxs_third");
    f.wb.refresh_scope_context();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !f.reaches("ran") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the pass learns a sign-in while it runs");
    f.wb.shutdown().await;
    runs.await.expect("ends with the workbench");
}

/// The update path: Ada ran sessions in the version that synced them, updated, and signed in again before she first
/// opened this one. Her old token is gone, so Gateway never names the sign-in those runs were under.
#[tokio::test]
async fn a_synced_session_stays_reachable_after_an_update_and_a_new_sign_in() {
    let mut f = Fixture::new("ada", deleted).await;
    for id in ["synced", "local"] {
        f.thread(id);
        f.wb.store().set_owner_identity(id, "ada-before").expect("ran");
    }
    f.old_build(
        "insert into session_sync_threads(thread_id,scope,owner,sync_id) values('synced','gw|acme','ada','sync-s');
         drop table if exists sign_in_people;
         drop table if exists sign_ins_earlier;",
    );
    f.sign_in("ada", "nxs_second");
    f.wb = open(&f.root, &f.host);
    assert!(!f.reaches("synced"), "not before Gateway said whose the new sign-in is");
    f.wb.delete_copies_once().await;
    assert!(f.reaches("synced"));
    assert!(!f.reaches("local"), "the earlier version knew no person for it either");

    f.sign_in("bob", "nxs_bob");
    f.wb.delete_copies_once().await;
    assert!(!f.reaches("synced"), "another person");
    // Bob ran it in this version, and Gateway did not say who he is: his run counts, not the old copy.
    f.wb.store().set_owner_identity("synced", "bob-unnamed").expect("ran");
    f.sign_in("ada", "nxs_third");
    f.wb = open(&f.root, &f.host);
    f.wb.delete_copies_once().await;
    assert!(
        !f.reaches("synced"),
        "only the first start takes sign-ins as an earlier version's"
    );
}

#[tokio::test]
async fn a_stopped_session_is_never_reachable_by_another_person() {
    let f = adas_computer().await;
    f.sign_in("bob", "nxs_bob");
    assert!(!f.reaches("synced") && !f.reaches("ran"));
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    assert!(!f.reaches("synced") && !f.reaches("ran"), "known, and not hers");

    // Bob's run on a session Ada once synced: it is the last run's person who counts, even while unknown.
    f.wb.store()
        .set_owner_identity("synced", &crate::session_choice::sign_in_identity("nxs_bob"))
        .expect("ran");
    assert!(f.reaches("synced"));
    f.sign_in("ada", "nxs_second");
    f.wb.delete_copies_once().await;
    assert!(!f.reaches("synced") && f.reaches("ran"));
    f.wb.store().set_owner_identity("synced", "never-asked").expect("ran");
    assert!(!f.reaches("synced"), "an unknown person is not a match");
}

#[tokio::test]
async fn a_credential_that_is_no_persons_matches_no_one_and_is_asked_once() {
    let f = adas_computer().await;
    // Gateway names no user for a machine's token.
    f.sign_in("", "nxs_machine");
    f.wb.store().set_owner_identity("ran", "machine-before").expect("ran");
    f.wb.store().set_sign_in_person("machine-before", None).expect("kept");
    f.asked.lock().expect("asked").clear();
    for _ in 0..2 {
        assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    }
    assert_eq!(f.asked.lock().expect("asked").len(), 1);
    assert!(!f.reaches("synced") && !f.reaches("ran"), "two unknowns are no match");
}

#[tokio::test]
async fn session_sync_sends_the_deletions_itself_while_it_runs() {
    let f = Fixture::new("ada", deleted).await;
    f.old_build(MARKER);
    let ada = crate::session_sync::Identity {
        scope: SCOPE.into(),
        user: "ada".into(),
    };
    *f.host.sync.lock().expect("sync") = Some(Arc::new(crate::session_sync::test_backend::SignedIn(ada)));
    assert_eq!(f.wb.delete_copies_once().await, Left::Nothing);
    assert_eq!((f.deletions().len(), f.waiting()), (0, 1));
    let first = crate::session_choice::sign_in_identity("nxs_token");
    let known = f.wb.reader().sign_in_person(&first).expect("reads").flatten();
    assert_eq!(known.as_deref(), Some("ada"), "it still learns whose the sign-in is");
}

#[tokio::test]
async fn with_sync_off_a_session_synced_for_another_person_is_not_the_persons() {
    use crate::app_actions::{Owned, Targets};
    let f = adas_computer().await;
    let owns = |id: &str| Owned::new(&f.wb).session(id).is_ok();
    assert!(owns("synced") && owns("unknown"));
    f.sign_in("bob", "nxs_bob");
    f.wb.delete_copies_once().await;
    assert!(!owns("synced"), "Ada's");
    assert!(owns("unknown"), "it lives only here, for whoever is signed in");
}
