//! What terminals do beyond the shared scenarios.

use std::sync::Arc;
use std::time::Duration;

// Only the Unix tests type into a terminal.
#[cfg(unix)]
use base64::Engine;
#[cfg(unix)]
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_protocol::wire::Time;
use nexus_workbench::process::Shell;
use nexus_workbench::shell_pty::{Limits, Shells};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, host, made};

async fn open(host: &mut Host, session: &str) -> Value {
    let args = json!({"session": session, "cols": 80, "rows": 24, "idempotencyKey": format!("open-{session}")});
    call(host, "openTerminal", args).await["ok"]["terminal"]["id"].clone()
}

#[test]
fn a_whole_second_comes_before_its_fractions() {
    let mut times = [
        "2026-12-23T18:50:05.001Z",
        "2026-12-23T18:50:05Z",
        "2026-12-23T18:50:04.999Z",
    ]
    .map(|time| Time(time.into()));
    times.sort_by_cached_key(super::terminals::moment);
    assert_eq!(
        times.map(|time| time.0),
        [
            "2026-12-23T18:50:04.999Z",
            "2026-12-23T18:50:05Z",
            "2026-12-23T18:50:05.001Z"
        ]
    );
}

#[test]
fn a_deleted_session_closes_its_shells_only() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let (mine, other) = (open(&mut host, "a").await, open(&mut host, "b").await);
        let watched = call(&mut host, "watchTerminal", json!({"session": "a", "terminal": mine})).await;
        assert_eq!(watched["ok"]["head"], 0, "{watched}");
        host.send(json!({"id": 2, "call": "deleteSession", "args": {"session": "a", "idempotencyKey": "k"}}))
            .await;
        let mut seen = [frame(&mut host).await, frame(&mut host).await];
        seen.sort_by_key(|frame| frame["id"].is_null());
        assert_eq!(seen[0]["ok"], json!({}), "{seen:?}");
        assert_eq!(seen[1]["event"], "subscriptionEnded", "{seen:?}");
        assert_eq!(seen[1]["payload"]["error"]["code"], "session_deleted");
        let left = host.server.shells.as_ref().expect("shells");
        assert_eq!(left.len(), 1);
        assert_eq!(left.terminals("b")[0].id, other);
    });
}

/// An app offers to close an idle shell, so a server that cannot tell says nothing.
#[test]
fn a_shell_is_idle_only_where_the_host_can_tell() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        open(&mut host, "a").await;
        let listed = call(&mut host, "listTerminals", json!({"session": "a"})).await;
        let shell = &listed["ok"]["terminals"][0];
        assert_eq!(shell["state"], "running", "{listed}");
        let idle = if cfg!(unix) { json!(true) } else { Value::Null };
        assert_eq!(shell["idle"], idle, "{listed}");
    });
}

#[test]
fn a_deleted_session_ends_the_watch_on_its_list() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        call(&mut host, "watchTerminals", json!({"session": "a"})).await;
        host.send(json!({"id": 2, "call": "deleteSession", "args": {"session": "a", "idempotencyKey": "k"}}))
            .await;
        // The watch looks again after a moment, also when nothing tells it to.
        host.advance(5_000).await;
        let ended = loop {
            let frame = frame(&mut host).await;
            if frame["event"] == "subscriptionEnded" {
                break frame;
            }
        };
        assert_eq!(ended["payload"]["error"]["code"], "session_deleted", "{ended}");
    });
}

#[test]
fn a_shell_is_not_reached_through_another_session() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let id = open(&mut host, "a").await;
        let args = json!({"session": "b", "terminal": id, "data": "eA==", "idempotencyKey": "k"});
        let refused = call(&mut host, "writeTerminal", args).await;
        assert_eq!(refused["error"]["code"], "terminal_not_found", "{refused}");
    });
}

/// A push of `watchTerminals` that shows the shell with this `idle`.
#[cfg(unix)]
fn shows(frame: &Value, id: &Value, idle: bool) -> bool {
    let rows = frame["payload"]["terminals"].as_array();
    frame["event"] == "terminalsChanged"
        && rows.is_some_and(|rows| rows.iter().any(|row| row["id"] == *id && row["idle"] == idle))
}

/// Nothing calls the server when a program starts or ends, so the watch looks by itself.
#[cfg(unix)]
#[tokio::test]
async fn a_watch_on_the_list_tells_when_a_shell_is_busy_and_idle() {
    let mut host = made(&["a", "b"], json!({})).await;
    let path = Arc::new(|| std::env::var("PATH").unwrap_or_default());
    let shells = Shells::new(Shell::sh(), path, Limits::default());
    Arc::get_mut(&mut host.server).expect("no client yet").shells = Some(shells);
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    until(&mut host, |frame| frame["hello"].is_object()).await;
    host.send(json!({"id": 1, "call": "watchTerminals", "args": {"session": "a"}}))
        .await;
    let first = until(&mut host, |frame| frame["event"] == "terminalsChanged").await;
    let none = json!({"session": "a", "reset": true, "more": false, "terminals": [], "removed": []});
    assert_eq!(first["payload"], none);

    for (id, session) in [(2, "b"), (3, "a")] {
        let args = json!({"session": session, "cols": 80, "rows": 24, "idempotencyKey": format!("k-{id}")});
        host.send(json!({"id": id, "call": "openTerminal", "args": args})).await;
    }
    let opened = until(&mut host, |frame| frame["id"] == 3).await;
    let id = opened["ok"]["terminal"]["id"].clone();
    let told = until(&mut host, |frame| shows(frame, &id, true)).await;
    let rows = told["payload"]["terminals"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "only this session's: {told}");

    let keys = STANDARD.encode(b"sleep 2\n");
    let args = json!({"session": "a", "terminal": id, "data": keys, "idempotencyKey": "k-4"});
    host.send(json!({"id": 4, "call": "writeTerminal", "args": args})).await;
    until(&mut host, |frame| shows(frame, &id, false)).await;
    until(&mut host, |frame| shows(frame, &id, true)).await;
}

/// On a person's computer too. The agent's tools read what the workbench has, and a private terminal is not there: a
/// shell, or a command that the person runs in one.
#[test]
fn the_agent_sees_nothing_of_a_private_terminal() {
    on_a_still_clock(async {
        let mut host = made(&["a"], json!({})).await;
        host.signs_out();
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        let hello = frame(&mut host).await;
        assert!(hello["hello"]["limits"]["terminals"].is_u64(), "{hello}");
        for (key, command) in [("k1", Value::Null), ("k2", json!("make deploy"))] {
            let mut args = json!({"session": "a", "cols": 80, "rows": 24, "idempotencyKey": key});
            if command.is_string() {
                args["command"] = command;
            }
            let opened = call(&mut host, "openTerminal", args).await;
            let terminal = &opened["ok"]["terminal"];
            assert_eq!(terminal["kind"], "shell", "{opened}");
            let id = terminal["id"].as_str().expect("an id");
            let workbench = host.server.api.workbench();
            assert!(workbench.follow_command("a", id).is_err(), "{opened}");
            let (shared, _) = workbench.session_commands("a", None, None).expect("a page");
            assert!(shared.is_empty(), "{shared:?}");
        }
        let listed = call(&mut host, "listTerminals", json!({"session": "a"})).await;
        assert_eq!(
            listed["ok"]["terminals"].as_array().map(Vec::len),
            Some(2),
            "the person's app has both"
        );
    });
}

/// The frames up to the first that `is`, on a clock that runs.
pub(super) async fn until(host: &mut Host, is: impl Fn(&Value) -> bool) -> Value {
    let found = async {
        loop {
            match host.receive().await {
                Received::Frame(frame) if is(&frame) => return frame,
                Received::Frame(_) => {}
                Received::Quiet => tokio::time::sleep(Duration::from_millis(5)).await,
                other => panic!("a frame, not {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), found)
        .await
        .expect("the frame in time")
}

/// The program in a real shell reads no keys, so what is typed waits in `writeTerminal`.
#[cfg(unix)]
#[tokio::test]
async fn a_terminal_closes_while_its_program_reads_no_keys() {
    let mut host = made(&["a"], json!({})).await;
    let path = Arc::new(|| std::env::var("PATH").unwrap_or_default());
    let shells = Shells::new(Shell::sh(), path, Limits::default());
    Arc::get_mut(&mut host.server).expect("no client yet").shells = Some(shells);
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    until(&mut host, |frame| frame["hello"].is_object()).await;
    let send = |id: u64, name: &str, mut args: Value| {
        args["session"] = json!("a");
        args["idempotencyKey"] = json!(format!("k-{id}"));
        json!({"id": id, "call": name, "args": args})
    };
    host.send(send(1, "openTerminal", json!({"cols": 80, "rows": 24})))
        .await;
    let opened = until(&mut host, |frame| frame["id"] == 1).await;
    let id = opened["ok"]["terminal"]["id"].clone();
    let types = |keys: &[u8]| json!({"terminal": id, "data": STANDARD.encode(keys)});

    host.send(json!({"id": 2, "call": "watchTerminal", "args": {"session": "a", "terminal": id}}))
        .await;
    // The quotes keep the word out of the echo of the command.
    host.send(send(
        3,
        "writeTerminal",
        types(b"stty raw -echo; echo re''ady; exec sleep 60\n"),
    ))
    .await;
    let printed = std::cell::RefCell::new(Vec::new());
    until(&mut host, |frame| {
        let data = frame["payload"]["data"].as_str().unwrap_or_default();
        printed.borrow_mut().extend(STANDARD.decode(data).expect("base64"));
        String::from_utf8_lossy(&printed.borrow()).contains("ready")
    })
    .await;

    // More than the system keeps for a program that reads nothing.
    for id in 4..12 {
        host.send(send(id, "writeTerminal", types(&[b'x'; 16 * 1024]))).await;
    }
    host.send(send(20, "closeTerminal", json!({"terminal": id}))).await;
    // The close ends the program, and frees the keys that waited: each call has its answer, in any order. The first
    // keys went to the program's terminal, and no others go to one that is closed.
    for _ in 4..=12 {
        let answer = until(&mut host, |frame| frame["id"].as_u64().is_some_and(|id| id >= 4)).await;
        match answer["id"].as_u64() {
            Some(20) => assert_eq!(answer["ok"], json!({}), "{answer}"),
            // macOS ends the write with an error, and Linux once the host has read the keys away.
            Some(4) => {}
            _ => assert_eq!(answer["error"]["code"], "terminal_not_found", "{answer}"),
        }
    }
    assert!(host.server.shells.as_ref().expect("shells").is_empty());
}

/// A program typed into a shell holds the service, as a command does, until it ends. A shell at its prompt holds
/// nothing: it would keep the service up for good.
#[cfg(windows)]
#[tokio::test]
async fn a_program_in_a_windows_shell_holds_the_service_until_it_ends() {
    /// A cold runner can need 20 s to start a shell. A hang fails here.
    const SLOW: Duration = Duration::from_secs(90);

    let path = Arc::new(|| std::env::var("PATH").unwrap_or_default());
    let shells = Shells::new(Shell::Login, path, Limits::default());
    let args = nexus_workbench::shell_pty::OpenArgs {
        cols: 80,
        rows: 24,
        ..Default::default()
    };
    let id = shells.open(std::env::temp_dir(), &args).expect("a shell");
    let mut cursor = 0;
    let mut screen = Vec::new();
    // Before the shell runs, its terminal asks an app where the cursor is.
    for (shows, keys) in [("\x1b[6n", "\x1b[1;1R"), (">", "")] {
        let shown = async {
            while !String::from_utf8_lossy(&screen).contains(shows) {
                let read = shells.read(&id, cursor, Duration::from_secs(1)).await.expect("read");
                assert!(!read.exited, "{:?}", String::from_utf8_lossy(&screen));
                cursor = read.next;
                screen.extend(read.bytes());
            }
        };
        let shown = tokio::time::timeout(SLOW, shown).await;
        assert!(shown.is_ok(), "no {shows:?}: {:?}", String::from_utf8_lossy(&screen));
        shells.input(&id, keys.as_bytes()).expect("typed");
    }
    assert!(!shells.any_busy(), "a shell at its prompt");

    let becomes = async |busy: bool| {
        let done = async {
            while shells.any_busy() != busy {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let done = tokio::time::timeout(SLOW, done).await;
        assert!(done.is_ok(), "never {}", if busy { "busy" } else { "idle" });
    };
    // A second shell in the first: it runs until the test ends it.
    shells.input(&id, b"cmd /d\r").expect("typed");
    becomes(true).await;
    shells.input(&id, b"exit\r").expect("typed");
    becomes(false).await;
    shells.close(&id).expect("closed");
}
