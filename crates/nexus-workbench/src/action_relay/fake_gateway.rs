//! A Gateway on a loopback port for the relay's tests: it answers each request from a table the test gives, and keeps
//! each request it saw.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// One request: method, path with its query, the headers by lower-case name, and the JSON body.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Value,
}

/// A route: method and path with its query.
pub(crate) type Route<'a> = (&'a str, &'a str);
/// An answer: status and JSON body.
pub(crate) type Answer = (u16, Value);

pub(crate) struct FakeGateway {
    pub url: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeGateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeGateway {
    /// Answers `GET /v1/tenants/me` with `features`, and `routes[(method, path)]` with its status and body. Anything
    /// else is 404 `not_found`.
    pub(crate) async fn start(features: Value, routes: Vec<(Route<'_>, Answer)>) -> FakeGateway {
        let routes: HashMap<(String, String), (u16, Value)> = routes
            .into_iter()
            .map(|((method, path), answer)| ((method.to_string(), path.to_string()), answer))
            .collect();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let log = seen.clone();
        let task = nexus_task::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let Some(request) = read(&mut stream).await else {
                    continue;
                };
                let key = (request.method.clone(), request.path.clone());
                log.lock().expect("log").push(request);
                let (status, body) = if key == ("GET".into(), "/v1/tenants/me".into()) {
                    (200, json!({"tenant": {"id": "ten_1"}, "features": features}))
                } else {
                    routes.get(&key).cloned().unwrap_or_else(|| {
                        (
                            404,
                            json!({"error": {"code": "not_found", "message": "no such endpoint"}}),
                        )
                    })
                };
                let text = body.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                    text.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        FakeGateway { url, seen, task }
    }

    /// A client signed in to it with `key`.
    pub(crate) fn client(&self, key: &str) -> nexus_client::Client {
        nexus_client::install_tls();
        let mut options = nexus_client::ClientOptions::new(&self.url);
        options.api_key = Some(key.into());
        nexus_client::Client::new(options)
    }

    /// The requests to `path`, not counting the account reads.
    pub(crate) fn to(&self, path: &str) -> Vec<Seen> {
        let seen = self.seen.lock().expect("log");
        seen.iter().filter(|seen| seen.path == path).cloned().collect()
    }
}

async fn read(stream: &mut tokio::net::TcpStream) -> Option<Seen> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = stream.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut lines = head.lines();
    let mut start = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (start.next()?.to_string(), start.next()?.to_string());
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let length: usize = headers.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut body = buf[end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        body.extend_from_slice(&chunk[..n]);
    }
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Some(Seen {
        method,
        path,
        headers,
        body,
    })
}
