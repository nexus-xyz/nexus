//! The engine binary sends only Video calls under the launcher's Video grant.

use std::io::Write;
use std::net::TcpListener;
use std::process::Stdio;

use nexus_workbench::app_socket::read_request;
use nexus_workbench::mcp_servers::{APP_ADDRESS_VAR, APP_TOKEN_VAR};
use serde_json::{Value, json};

#[test]
fn video_stdio_identifies_the_server_and_keeps_the_grant_off_stdout() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("test socket");
    let mut child = nexus_workbench::process::command(env!("CARGO_BIN_EXE_nexus-host"))
        .arg("--video-mcp")
        .env_clear()
        .env(APP_ADDRESS_VAR, listener.local_addr().expect("address").to_string())
        .env(APP_TOKEN_VAR, "test-grant")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start Video");
    let message = json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"video_timeline"}});
    writeln!(child.stdin.take().expect("stdin"), "{message}").expect("write");
    listener.set_nonblocking(true).expect("nonblocking");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut stream = loop {
        if let Ok((stream, _)) = listener.accept() {
            break stream;
        }
        assert!(child.try_wait().expect("status").is_none() && std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let request = read_request(&stream).expect("request");
    assert_eq!(request, json!({"message":message,"tools":"video","token":"test-grant"}));
    let answer =
        json!({"jsonrpc":"2.0","id":7,"result":{"content":[{"type":"text","text":"Intro, revision aabbccdd"}]}});
    writeln!(stream, "{answer}").expect("reply");
    let output = child.wait_with_output().expect("end");
    assert!(output.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&output.stdout).expect("answer"), answer);
}

#[test]
fn cancelling_an_mcp_call_closes_its_relay_while_the_call_still_waits() {
    use std::io::Read as _;
    let listener = TcpListener::bind("127.0.0.1:0").expect("test socket");
    let mut child = nexus_workbench::process::command(env!("CARGO_BIN_EXE_nexus-host"))
        .arg("--video-mcp")
        .env_clear()
        .env(APP_ADDRESS_VAR, listener.local_addr().expect("address").to_string())
        .env(APP_TOKEN_VAR, "test-grant")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start Video");
    let mut input = child.stdin.take().expect("stdin");
    let call = json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"video_export"}});
    writeln!(input, "{call}").expect("write");
    let (mut stream, _) = listener.accept().expect("connected");
    assert_eq!(read_request(&stream).expect("request")["message"], call);
    let cancel = json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}});
    writeln!(input, "{cancel}").expect("cancel");
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .expect("timeout");
    let closed = stream.read(&mut [0]);
    drop(input);
    drop(stream);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(closed.expect("closed during cancellation"), 0);
}
