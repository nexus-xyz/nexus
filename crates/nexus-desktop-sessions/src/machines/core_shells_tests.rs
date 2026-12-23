use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide};

use super::super::core_log::tests::{connect, live, opened, watched};
use super::super::tests::until;
use super::*;

async fn next(side: &mut ServerSide) -> Value {
    serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON")
}

fn answer(side: &ServerSide, call: &Value, mut answer: Value) {
    answer["id"] = call["id"].clone();
    side.send(Incoming::Text(answer.to_string()));
}

/// A push on the shell's subscription. The session's own is number 1.
fn push(side: &ServerSide, event: &str, payload: Value) {
    let push = json!({"event": event, "sub": 2, "payload": payload});
    side.send(Incoming::Text(push.to_string()));
}

fn output(side: &ServerSide, at: u64, text: &str, truncated: bool) {
    let payload = json!({"terminal": "tm_1", "at": at, "data": STANDARD.encode(text), "truncated": truncated});
    push(side, "terminalOutput", payload);
}

fn open(machines: &Machines, machine: &str) -> oneshot::Receiver<Result<Value, String>> {
    let args = json!({"threadId": "t1", "projectId": null, "cols": 80, "rows": 24, "command": null});
    machines.shell(machine, shell_pty::OPEN, args)
}

fn read(machines: &Machines, machine: &str, after: u64, wait: u64) -> oneshot::Receiver<Result<Value, String>> {
    let args = json!({"id": "tm_1", "after": after, "waitMs": wait});
    machines.shell(machine, shell_pty::READ, args)
}

/// Session `t1` as it comes over the protocol, and the server's side of the connection.
async fn followed(machines: &Machines, machine: &str, connections: &mut MemoryServer) -> ServerSide {
    machines.transcript(machine, "t1", false);
    let side = watched(connections, 2).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server(machine, read) == Some(true)).await;
    side
}

fn terminal() -> Value {
    json!({"terminal": {
        "id": "tm_1", "kind": "shell", "title": "Terminal", "state": "running", "cols": 80, "rows": 24,
        "driver": "person", "head": 0, "createdAt": "2026-12-22T07:00:00Z",
    }})
}

/// The shell opens, and its watch starts from cursor `after`.
async fn watch(side: &mut ServerSide, after: u64) {
    let call = next(side).await;
    assert_eq!(call["call"], "watchTerminal");
    assert_eq!(
        call["args"],
        json!({"session": "cs_1", "terminal": "tm_1", "after": after})
    );
    answer(side, &call, json!({"ok": {"sub": 2, "head": after}}));
}

fn out(data: &str, next: u64, truncated: bool) -> Result<Value, String> {
    Ok(json!({
        "data": STANDARD.encode(data), "next": next, "exited": false, "exitCode": null, "truncated": truncated,
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_goes_through_the_server_that_has_the_session() {
    let machines = opened("shell1");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "shell1", &mut connections).await;

    let shell = open(&machines, "shell1");
    let call = next(&mut side).await;
    assert_eq!(call["call"], "openTerminal");
    assert_eq!(
        (&call["args"]["session"], &call["args"]["cols"], &call["args"]["rows"]),
        (&json!("cs_1"), &json!(80), &json!(24))
    );
    answer(&side, &call, json!({"ok": terminal()}));
    assert_eq!(shell.await.expect("an answer"), Ok(json!({"id": "tm_1"})));

    // Nothing new in the wait: the reader asks again from the same cursor, on the same subscription.
    let quiet = read(&machines, "shell1", 0, 1);
    watch(&mut side, 0).await;
    assert_eq!(quiet.await.expect("an answer"), out("", 0, false));
    output(&side, 0, "$ ", false);
    assert_eq!(
        read(&machines, "shell1", 0, 20_000).await.expect("an answer"),
        out("$ ", 2, false)
    );

    // Typing goes in pieces the server takes, in order.
    let typed = json!({"id": "tm_1", "data": STANDARD.encode("make\n")});
    let typed = machines.shell("shell1", shell_pty::INPUT, typed);
    for piece in ["make", "\n"] {
        let call = next(&mut side).await;
        assert_eq!(call["call"], "writeTerminal");
        assert_eq!(call["args"]["data"], STANDARD.encode(piece));
        answer(&side, &call, json!({"ok": {}}));
    }
    assert_eq!(typed.await.expect("an answer"), Ok(Value::Null));
    let resized = json!({"id": "tm_1", "cols": 120, "rows": 40});
    let resized = machines.shell("shell1", shell_pty::RESIZE, resized);
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["cols"]),
        (&json!("resizeTerminal"), &json!(120))
    );
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(resized.await.expect("an answer"), Ok(Value::Null));

    // The connection drops, and the output goes on from the last byte.
    drop(side);
    let mut side = watched(&mut connections, 2).await;
    watch(&mut side, 2).await;
    output(&side, 9, "done", true);
    assert_eq!(
        read(&machines, "shell1", 2, 20_000).await.expect("an answer"),
        out("done", 13, true)
    );
    push(&side, "terminalExit", json!({"terminal": "tm_1", "exitCode": 3}));
    let end = json!({"data": "", "next": 13, "exited": true, "exitCode": 3, "truncated": false});
    assert_eq!(read(&machines, "shell1", 13, 20_000).await.expect("an answer"), Ok(end));

    let closed = machines.shell("shell1", shell_pty::CLOSE, json!({"id": "tm_1"}));
    let call = next(&mut side).await;
    assert_eq!(call["call"], "closeTerminal");
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(closed.await.expect("an answer"), Ok(Value::Null));
    // Nothing of it stays: the id is unknown here, so the machine would answer.
    let gone = read(&machines, "shell1", 13, 1).await.expect("an answer");
    assert_eq!(gone, Err(super::super::NOT_HERE.to_owned()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_that_is_gone_says_that_it_closed() {
    let machines = opened("shell2");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "shell2", &mut connections).await;
    let shell = open(&machines, "shell2");
    let call = next(&mut side).await;
    answer(&side, &call, json!({"ok": terminal()}));
    shell.await.expect("an answer").expect("a shell");
    let read = read(&machines, "shell2", 0, 20_000);
    let call = next(&mut side).await;
    let error = json!({"type": "not_found", "code": "terminal_not_found", "message": "No such terminal."});
    answer(&side, &call, json!({"error": error}));
    assert_eq!(read.await.expect("an answer"), Err(shell_pty::CLOSED.to_owned()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_the_server_does_not_open_opens_on_the_machine() {
    let machines = opened("shell3");
    // Not followed over the protocol yet.
    let early = open(&machines, "shell3").await.expect("an answer");
    assert_eq!(early, Err(super::super::NOT_HERE.to_owned()));
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "shell3", &mut connections).await;
    // A project's command, which only the machine runs.
    let command = json!({"threadId": "t1", "projectId": null, "cols": 80, "rows": 24, "command": "make"});
    assert!(machines.shell_over_core("shell3", shell_pty::OPEN, &command).is_none());
    // A refusal.
    let shell = open(&machines, "shell3");
    let call = next(&mut side).await;
    let error = json!({"type": "rate_limit_error", "code": "terminal_limit", "message": "Too many."});
    answer(&side, &call, json!({"error": error}));
    assert_eq!(shell.await.expect("an answer"), Err(super::super::NOT_HERE.to_owned()));
}
