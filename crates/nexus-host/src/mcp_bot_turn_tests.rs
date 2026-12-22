use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};

use nexus_client::mcp::LocalTool;
use nexus_client::{Error, Method};
use serde_json::{Value, json};

use super::Forward;
use crate::app_relay::bot_turn::TOOLS;

/// A host that answers each request with `answer(message)`, or closes the connection without a reply when it gives
/// None. It keeps every request it got, envelope included.
fn host(answer: fn(&Value) -> Option<Value>) -> (SocketAddr, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("connection");
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).expect("request");
            let request: Value = serde_json::from_str(line.trim()).expect("request json");
            log.lock().expect("log").push(request.clone());
            if let Some(reply) = answer(&request["message"]) {
                writeln!(stream, "{reply}").expect("reply");
            }
        }
    });
    (address, seen)
}

/// The messages the host got, without their envelope.
fn messages(seen: &Mutex<Vec<Value>>) -> Vec<Value> {
    seen.lock()
        .expect("log")
        .iter()
        .map(|request| request["message"].clone())
        .collect()
}

/// Opens every call as `c1`. A request to `/v1/forbidden` fails as Gateway's 403, one to `/v1/gone` is refused, and
/// any other request succeeds.
fn opens(message: &Value) -> Option<Value> {
    Some(if message.get("open").is_some() {
        json!({ "call": "c1" })
    } else {
        match message["path"].as_str() {
            Some("/v1/forbidden") => json!({ "failure": { "status": 403, "message": "no", "code": "forbidden" } }),
            Some("/v1/gone") => json!({ "refused": "This tool call has ended." }),
            Some(_) => json!({ "result": { "ok": true } }),
            None => json!({}),
        }
    })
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

fn send(forward: &Forward, path: &str) -> Option<nexus_client::Result<Value>> {
    forward.send(None, &[], &Method::GET, path, None)
}

#[test]
fn a_local_tool_runs_without_the_host() {
    let (address, seen) = host(opens);
    let forward = forward(address);
    let answer = forward.around(&call("terminal_run"), &[local("terminal_run")], || {
        assert!(send(&forward, "/v1/x").is_none());
        Some(json!("local"))
    });
    assert_eq!(answer, Some(json!("local")));
    assert!(seen.lock().expect("log").is_empty());
}

#[test]
fn a_refused_call_answers_with_the_refusal_and_never_runs() {
    let (address, _) = host(|_| Some(json!({ "refused": "The turn ended." })));
    let answer = forward(address).around(&call("createPage"), &[], || panic!("a refused call ran"));
    let answer = answer.expect("an answer");
    assert_eq!(answer["id"], 7);
    assert_eq!(answer["result"]["isError"], true);
    assert_eq!(answer["result"]["content"][0]["text"], "The turn ended.");
}

#[test]
fn an_open_call_sends_its_requests_through_the_host_then_closes() {
    let (address, seen) = host(opens);
    let forward = forward(address);
    let headers = [("x-request".to_string(), "r1".to_string())];
    let body = json!({ "title": "Notes" });
    let answer = forward.around(&call("createPage"), &[], || {
        let sent = forward.send(Some("key".into()), &headers, &Method::POST, "/v1/pages", Some(&body));
        Some(sent.expect("sent through the host").expect("a result"))
    });
    assert_eq!(answer, Some(json!({ "ok": true })));
    assert!(
        send(&forward, "/v1/x").is_none(),
        "a request after the call went through the host"
    );
    let requests = seen.lock().expect("log").clone();
    assert!(
        requests
            .iter()
            .all(|request| request["tools"] == TOOLS && request["token"] == "credential")
    );
    let messages = messages(&seen);
    assert_eq!(
        messages[0]["open"],
        json!({ "tool": "createPage", "arguments": { "a": 1 } })
    );
    assert_eq!(
        messages[1],
        json!({ "call": "c1", "method": "POST", "path": "/v1/pages", "headers": [["x-request", "r1"]],
                "apiKey": "key", "body": { "title": "Notes" } })
    );
    assert_eq!(messages[2], json!({ "close": "c1" }));
    assert_eq!(messages.len(), 3);
}

#[test]
fn a_send_the_host_fails_or_refuses_is_an_error() {
    let (address, _) = host(opens);
    let forward = forward(address);
    forward.around(&call("createPage"), &[], || {
        match send(&forward, "/v1/forbidden").expect("sent through the host") {
            Err(Error::Core(error)) => assert_eq!((error.status, error.code.as_deref()), (403, Some("forbidden"))),
            other => panic!("Gateway's 403 came back as {other:?}"),
        }
        assert!(matches!(
            send(&forward, "/v1/gone").expect("sent through the host"),
            Err(Error::Transport(_))
        ));
        None
    });
}

#[test]
fn a_call_that_is_not_the_turns_own_goes_direct() {
    let (address, seen) = host(|_| Some(json!({ "direct": true })));
    let forward = forward(address);
    let answer = forward.around(&call("createPage"), &[], || {
        assert!(send(&forward, "/v1/x").is_none());
        Some(json!("direct"))
    });
    assert_eq!(answer, Some(json!("direct")));
    assert_eq!(messages(&seen).len(), 1, "a direct call was closed at the host");
}

#[test]
fn without_an_answer_from_the_host_the_call_runs_as_before() {
    let (address, _) = host(|_| None);
    let forward = forward(address);
    let answer = forward.around(&call("createPage"), &[], || {
        assert!(send(&forward, "/v1/x").is_none());
        Some(json!("before"))
    });
    assert_eq!(answer, Some(json!("before")));
}
