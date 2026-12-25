//! The Commands pane's calls over the protocol, against this app's own workbench with commands that the test plays.

use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair_that_answers_pings};
use nexus_protocol_client::{Config, TokioRuntime};
use nexus_workbench::Workbench;
use nexus_workbench::core_test::{Facts, PlayedSession};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::{GpuiHost, GpuiMachine, fixture_host};
use super::*;
use crate::machines::tests::until;

const SCOPE: &str = "gateway|local-shells";
pub(crate) const SESSION: &str = "shells-1";

/// An app with one session, whose commands the test plays.
pub(crate) struct App {
    host: Arc<GpuiHost>,
    pub(crate) workbench: Workbench,
    pub(crate) api: nexus_workbench::api::Api,
    shells: Arc<LocalShells>,
    _session: PlayedSession,
    _root: tempfile::TempDir,
}

impl App {
    pub(crate) async fn new() -> App {
        let root = tempfile::tempdir().expect("a folder");
        let store = nexus_workbench::app_store::open(root.path(), true).expect("a store");
        let host = Arc::new(fixture_host(Arc::new(|| None)));
        host.swap_draft_scope(SCOPE, || {});
        let config = nexus_workbench::Config {
            scope: SCOPE.into(),
            terminal: true,
            ..nexus_workbench::Config::default()
        };
        let workbench = Workbench::new(store, host.clone(), config).expect("a workbench");
        let facts = Facts {
            id: SESSION.into(),
            title: SESSION.into(),
            scope: SCOPE.into(),
            folder: root.path().to_path_buf(),
            ..Facts::default()
        };
        let session = workbench.play_session(&facts, &[]).expect("a session");
        workbench.play_commands();
        let machine = Arc::new(GpuiMachine {
            host: host.clone(),
            home: root.path().to_path_buf(),
        });
        let api = nexus_workbench::api::Api::new(workbench.clone(), machine);
        host.session_logs
            .serve_here(api.clone(), &tokio::runtime::Handle::current(), |_| {});
        until("the connection", || host.session_logs.client().is_some()).await;
        App {
            host,
            workbench,
            api,
            shells: Arc::default(),
            _session: session,
            _root: root,
        }
    }

    pub(crate) fn plays(&self, id: &str, waits: bool, output: &str) {
        self.workbench
            .play_command(SESSION, id, Some("npm test"), waits, output);
    }

    async fn asks(&self, op: &str, args: Value) -> Result<Value, String> {
        let client = self.host.session_logs.client();
        let done = self.shells.call(client, SESSION, op, &args).await;
        done.expect("it goes over the protocol")
    }

    async fn does(&self, op: &str, args: Value) -> Value {
        self.asks(op, args)
            .await
            .unwrap_or_else(|error| panic!("{op}: {error}"))
    }

    /// The command as the older list has it.
    async fn listed(&self, id: &str) -> Value {
        let list = self.workbench.terminal(SESSION, "list", json!({}), true).await;
        let list = list.expect("the list");
        let found = list.as_array().expect("commands").iter().find(|one| one["id"] == id);
        found.cloned().unwrap_or(Value::Null)
    }

    /// The text after cursor `after`, and the next cursor.
    async fn reads(&self, id: &str, after: u64) -> (String, u64) {
        let read = self.does("read", json!({"id": id, "after": after})).await;
        let bytes: Vec<u8> = serde_json::from_value(read["bytes"].clone()).expect("bytes");
        let next = read["next"].as_u64().expect("a cursor");
        (String::from_utf8(bytes).expect("text"), next)
    }

    /// Reads on from `after` until something comes.
    async fn hears(&self, id: &str, after: u64) -> (String, u64) {
        for _ in 0..200 {
            let read = self.reads(id, after).await;
            if !read.0.is_empty() {
                return read;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the command printed nothing");
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.host.session_logs.close();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_answers_with_the_command_as_the_older_list_has_it() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", true, "");
    let run = json!({"id": "c1", "command": "npm test", "expected_command": "npm test"});
    let steps = [
        ("execute", run),
        ("move", json!({"id": "c1", "waits": false})),
        ("move", json!({"id": "c1", "waits": true})),
        ("take", json!({"id": "c1"})),
        ("rename", json!({"id": "c1", "name": "Tests"})),
        ("private", json!({"id": "c1"})),
        ("unhide", json!({"id": "c1"})),
    ];
    for (op, args) in steps {
        let answer = app.does(op, args).await;
        let listed = app.listed("c1").await;
        for (field, value) in answer.as_object().expect("a command") {
            // The older list leaves it out while the agent waits, and the pane then reads true.
            let left_out = if field == "waits" { json!(true) } else { Value::Null };
            let older = listed.get(field).cloned().unwrap_or(left_out);
            assert_eq!(&older, value, "{field} after {op}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_that_changed_since_the_person_read_it_does_not_run() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", true, "");
    let args = json!({"id": "c1", "command": "npm test", "expected_command": "npm run build"});
    app.asks("execute", args).await.expect_err("another command");
    assert_eq!(app.listed("c1").await["status"], "awaitingUser");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_declined_command_comes_back_for_review_or_leaves_the_list() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", true, "");
    app.does("decline", json!({"id": "c1"})).await;
    let again = app
        .does("request_user", json!({"review_of": "c1", "command": "npm test"}))
        .await;
    assert_eq!(again["status"], "awaitingUser");
    assert_ne!(again["id"], "c1");
    app.does("delete", json!({"id": "c1"})).await;
    assert_eq!(app.listed("c1").await, Value::Null);
    app.does("restore", json!({"id": "c1"})).await;
    assert_eq!(app.listed("c1").await["status"], "declined");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_persons_own_command_runs_at_once_with_its_name() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    let args = json!({"command": "brew install gh", "name": "Install gh", "request_id": "r1"});
    let ran = app.does("request_user", args).await;
    assert_eq!(
        (&ran["status"], &ran["name"]),
        (&json!("running"), &json!("Install gh"))
    );
    let shell = app.does("stage_shell", json!({"request_id": "r2"})).await;
    assert_eq!(
        (&shell["status"], &shell["interactive"], &shell["owner"]),
        (&json!("running"), &json!(true), &json!("user"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_gives_what_the_command_has_and_then_only_what_is_new() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", false, "one\n");
    // The first read has the output already, so an opened row is not empty.
    let (text, after) = app.reads("c1", 0).await;
    assert_eq!((text.as_str(), after), ("one\n", 4));
    assert_eq!(app.reads("c1", after).await, (String::new(), 4));

    app.does("take", json!({"id": "c1"})).await;
    app.does("input", json!({"id": "c1", "data": "é\r"})).await;
    let (text, after) = app.hears("c1", after).await;
    assert_eq!((text.as_str(), after), ("é\r", 7));

    // Another window starts from the first byte, and this one goes on from where it was.
    assert_eq!(app.reads("c1", 0).await.0, "one\né\r");
    app.workbench.command_prints("c1", b"two");
    app.workbench.command_exits("c1", 0);
    assert_eq!(app.hears("c1", after).await, ("two".to_owned(), 10));
    assert_eq!(app.reads("c1", 10).await, (String::new(), 10));
    app.asks("input", json!({"id": "c1", "data": "x"}))
        .await
        .expect_err("it ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_panes_own_size_is_no_error_on_a_command_that_ended() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", false, "one\n");
    app.workbench.command_exits("c1", 0);
    let size = json!({"id": "c1", "cols": 90, "rows": 25});
    assert_eq!(app.asks("resize", size).await, Ok(Value::Null));
    let typed = app.asks("input", json!({"id": "c1", "data": "x"})).await;
    assert!(typed.is_err(), "the person learns that nothing took the text");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_older_call_answers_where_the_protocol_cannot() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    app.plays("c1", false, "one\n");
    let client = app.host.session_logs.client();
    let read = json!({"id": "c1", "after": 0});
    let none = json!({"id": "gone", "after": 0});
    let shells = &app.shells;
    assert_eq!(shells.call(None, SESSION, "read", &read).await, None, "no engine");
    assert_eq!(shells.call(client.clone(), SESSION, "read", &none).await, None);
    assert_eq!(shells.call(client, SESSION, "submissions", &none).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_list_and_the_typed_text_are_as_the_older_calls_have_them() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new().await;
    // More than a page of commands that ended, below one that still runs.
    app.plays("runs", false, "");
    for at in 0..205 {
        let id = format!("c{at}");
        app.plays(&id, false, "");
        app.workbench.command_exits(&id, at % 2);
    }
    app.plays("asks", true, "");
    app.does("take", json!({"id": "runs"})).await;
    app.workbench.agent_types("runs", "ls\n");
    app.workbench.agent_types("runs", "cd src\n");
    let same = async |ended: &str| {
        let list = app.does("list", json!({})).await;
        let older = app.workbench.terminal(SESSION, "list", json!({}), true).await;
        let (list, older) = (list.as_array().expect("a list"), older.expect("the older list"));
        assert_eq!(list.len(), 207, "{ended}");
        for command in older.as_array().expect("a list") {
            let mine = list.iter().find(|one| one["id"] == command["id"]).expect("the command");
            for (field, value) in mine.as_object().expect("a command") {
                let left_out = if field == "waits" { json!(true) } else { Value::Null };
                assert_eq!(command.get(field).unwrap_or(&left_out), value, "{field} of {command}");
            }
        }
    };
    same("the first list").await;
    // Its end moves it from the first page to the last one.
    app.workbench.command_exits("runs", 0);
    tokio::time::sleep(FRESH).await;
    same("the list after an end").await;
    // This app's own change shows at once, also on an older page.
    app.does("rename", json!({"id": "c0", "name": "First"})).await;
    same("the list after a new name").await;

    let runs = json!({"id": "runs"});
    let typed = app.does("submissions", runs.clone()).await;
    let older = app.workbench.terminal(SESSION, "submissions", runs, true).await;
    assert_eq!(typed, json!({"inputs": ["ls\n", "cd src\n"], "truncated": false}));
    assert_eq!(Ok(typed), older);
}

/// The played engine's next connection, once it took the hello.
async fn connection(connections: &mut MemoryServer) -> ServerSide {
    let connection = tokio::time::timeout(Duration::from_secs(5), connections.next()).await;
    let mut side = connection.expect("in time").expect("a connection");
    side.receive().await.expect("the hello");
    let hello = json!({"hello": {
        "protocol": 2, "server": {"kind": "engine", "version": "1", "connection": "co_1"},
        "features": ["sessions", "terminals", "sharedCommands"], "auth": null, "now": "2026-12-22T07:00:00Z",
        "limits": {
            "frameBytes": 100_000, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1,
            "reconnectMaxMs": 1,
        },
    }});
    side.send(Incoming::Text(hello.to_string()));
    side
}

async fn call(side: &mut ServerSide) -> Value {
    let call = tokio::time::timeout(Duration::from_secs(5), side.receive()).await;
    serde_json::from_str(&call.expect("in time").expect("a call")).expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_whose_answer_was_lost_goes_again_with_its_key() {
    let (transport, mut connections) = pair_that_answers_pings();
    let config = Config::new("desktop", "1", "t".to_owned());
    let (client, driver) = Client::new(config, transport, TokioRuntime::default());
    tokio::runtime::Handle::current().spawn_boxed(driver.run());
    let mut side = connection(&mut connections).await;
    until("the connection", || client.hello().is_some()).await;

    let shells = Arc::<LocalShells>::default();
    let args = json!({"id": "c1", "data": "y\r"});
    let typed = shells.call(Some(client.clone()), SESSION, "input", &args);
    let engine = async {
        let first = call(&mut side).await;
        drop(side);
        let mut side = connection(&mut connections).await;
        let again = call(&mut side).await;
        side.send(Incoming::Text(json!({"id": again["id"], "ok": {}}).to_string()));
        (first, again, side)
    };
    let (typed, (first, again, _side)) = tokio::join!(typed, engine);
    assert_eq!(typed, Some(Ok(Value::Null)));
    assert_eq!(first["call"], "writeTerminal");
    assert_eq!(first["args"], again["args"], "the same key, so the keys count once");
}
