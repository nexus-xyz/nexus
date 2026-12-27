//! The real `nexus-host codex-login` process between a test and a fake Codex, on a fake Gateway. Each token is a
//! fixture.

// The fake Codex is a shell script.
#![cfg(unix)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// Prints each line it reads, prefixed, and asks for a new token once it is signed in. It ends when its input closes.
const CODEX: &str = r#"#!/bin/sh
echo "{\"method\":\"args\",\"params\":\"$*\"}"
env | grep -c fixture- | sed 's/.*/{"method":"env","params":&}/'
while read -r line; do
  printf '%s\n' "$line" >> "$0.heard"
  case "$line" in
    *account/login/start*)
      echo '{"id":"nexus-plan-login","result":{"type":"chatgptAuthTokens"}}'
      echo '{"id":5,"method":"account/chatgptAuthTokens/refresh","params":{"reason":"unauthorized"}}' ;;
  esac
done
exit 7
"#;

/// Answers each plan login request with the next token, and keeps the bodies.
fn gateway() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let bodies: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = bodies.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.expect("request"));
            let (mut line, mut length) = (String::new(), 0);
            while stream.read_line(&mut line).expect("header") > 2 {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().expect("length");
                }
                line.clear();
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).expect("body");
            let mut seen = seen.lock().expect("bodies");
            seen.push(String::from_utf8_lossy(&body).into_owned());
            let n = seen.len();
            let answer = json!({
                "maker": "chatgpt", "token": format!("fixture-{n}"), "version": format!("v{n}"), "accountId": "acct_1",
            })
            .to_string();
            let _ = write!(
                stream.get_mut(),
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (url, bodies)
}

#[test]
fn codex_runs_on_the_login_and_the_caller_sees_only_codex() {
    let dir = tempfile::tempdir().expect("host folder");
    let (gateway, bodies) = gateway();
    std::fs::write(
        dir.path().join("cloud.json"),
        r#"{"machineId":"bx_1","planLogin":true}"#,
    )
    .expect("cloud.json");
    nexus_client::config::write_private(
        &dir.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE),
        json!({ "gateway": gateway, "token": "nx_test", "label": "bx_1" })
            .to_string()
            .as_bytes(),
    )
    .expect("the machine's key");
    let codex = dir.path().join("codex");
    nexus_workbench::process::write_fake_script(&codex, CODEX);

    let mut host = nexus_workbench::process::command(env!("CARGO_BIN_EXE_nexus-host"))
        .arg("codex-login")
        .args([dir.path(), &codex])
        .args(["app-server", "-c", "model=x"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("nexus-host");
    let mut input = host.stdin.take().expect("input");
    input
        .write_all(b"{\"id\":1,\"method\":\"initialize\"}\n{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"thread/start\"}\n")
        .expect("write");
    let heard = dir.path().join("codex.heard");
    let lines = || -> Vec<Value> {
        std::fs::read_to_string(&heard)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).expect("JSON"))
            .collect()
    };
    let started = std::time::Instant::now();
    while lines().len() < 5 {
        assert!(started.elapsed().as_secs() < 30, "Codex heard only {:?}", lines());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(input);
    let output = host.wait_with_output().expect("output");
    assert_eq!(output.status.code(), Some(7), "Codex's own exit code");

    let heard = lines();
    assert_eq!(heard[2]["params"]["accessToken"], "fixture-1");
    // The thread and the new token come in either order, both after the sign-in.
    let answer = heard.iter().find(|line| line["id"] == 5).expect("the new token");
    assert_eq!(answer["result"]["accessToken"], "fixture-2");
    assert!(heard[3..].iter().any(|line| line["method"] == "thread/start"));
    assert_eq!(*bodies.lock().expect("bodies"), ["{}", r#"{"refused":"v1"}"#]);

    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("app-server -c model=x"), "{said}");
    assert!(said.contains(r#"{"method":"env","params":0}"#), "{said}");
    assert!(
        !said.contains("fixture-") && !said.contains("nexus-plan-login"),
        "{said}"
    );
    assert!(!String::from_utf8_lossy(&output.stderr).contains("fixture-"));
}
