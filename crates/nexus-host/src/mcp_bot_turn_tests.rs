use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};

use nexus_client::Method;
use nexus_client::mcp::LocalTool;
use serde_json::{Value, json};

use super::Forward;

/// A host that answers each request with `answer(message)` and keeps every message it got.
fn host(answer: fn(&Value) -> Value) -> (SocketAddr, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let request: Value = serde_json::from_str(line.trim()).unwrap();
            log.lock().unwrap().push(request["message"].clone());
            writeln!(stream, "{}", answer(&request["message"])).unwrap();
        }
    });
    (address, seen)
}

fn forward(address: SocketAddr) -> Forward {
    Forward {
        address,
        credential: "credential".into(),
        open: RefCell::new(None),
    }
}

fn call(tool: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": tool, "arguments": { "a": 1 } } })
}

fn local(name: &str) -> LocalTool<'static> {
    LocalTool {
        name: name.into(),
        description: String::new(),
        input_schema: json!({}),
        read_only: true,
        call: Box::new(|_| Value::Null),
    }
}

fn send(forward: &Forward) -> Option<nexus_client::Result<Value>> {
    forward.send(None, &[], &Method::GET, "/v1/x", None)
}

#[test]
fn a_local_tool_runs_without_the_host() {
    let (address, seen) = host(|_| json!({ "call": "c1" }));
    let forward = forward(address);
    let answer = forward.around(&call("terminal_run"), &[local("terminal_run")], || {
        assert!(send(&forward).is_none());
        Some(json!("local"))
    });
    assert_eq!(answer, Some(json!("local")));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_refused_call_answers_with_the_refusal_and_never_runs() {
    let (address, _) = host(|_| json!({ "refused": "The turn ended." }));
    let answer = forward(address).around(&call("createPage"), &[], || panic!("a refused call ran"));
    let answer = answer.unwrap();
    assert_eq!(answer["id"], 7);
    assert_eq!(answer["result"]["isError"], true);
    assert_eq!(answer["result"]["content"][0]["text"], "The turn ended.");
}

#[test]
fn an_open_call_sends_its_requests_through_the_host_then_closes() {
    let (address, seen) = host(|message| {
        if message.get("open").is_some() {
            json!({ "call": "c1" })
        } else if message.get("path").is_some() {
            json!({ "result": { "ok": true } })
        } else {
            json!({})
        }
    });
    let forward = forward(address);
    let answer = forward.around(&call("createPage"), &[], || {
        let sent = send(&forward).unwrap().unwrap();
        Some(sent)
    });
    assert_eq!(answer, Some(json!({ "ok": true })));
    assert!(
        send(&forward).is_none(),
        "a request after the call went through the host"
    );
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0]["open"],
        json!({ "tool": "createPage", "arguments": { "a": 1 } })
    );
    assert_eq!(
        (seen[1]["call"].clone(), seen[1]["path"].clone()),
        (json!("c1"), json!("/v1/x"))
    );
    assert_eq!(seen[2], json!({ "close": "c1" }));
    assert_eq!(seen.len(), 3);
}

#[test]
fn without_the_host_the_call_runs_as_before() {
    // Bind and drop a port, so nothing listens there.
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let forward = forward(address);
    let answer = forward.around(&call("createPage"), &[], || {
        assert!(send(&forward).is_none());
        Some(json!("direct"))
    });
    assert_eq!(answer, Some(json!("direct")));
}
