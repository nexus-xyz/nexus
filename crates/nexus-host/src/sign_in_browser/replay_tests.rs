use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

use super::*;

/// A command's callback server on a free port: it answers each request with the next of `answers`, and keeps the
/// request lines and bodies it got.
async fn command(answers: Vec<String>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    nexus_task::spawn(async move {
        for answer in answers {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let mut buffer = vec![0; 16 * 1024];
            let read = stream.read(&mut buffer).await.unwrap_or_default();
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let first = text.lines().next().unwrap_or_default().to_owned();
            let body = text.split("\r\n\r\n").nth(1).unwrap_or_default().to_owned();
            kept.lock().expect("seen").push(format!("{first} | {body}"));
            let _ = stream.write_all(answer.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    (port, seen)
}

fn answer(status: &str, location: Option<&str>) -> String {
    let location = location.map(|to| format!("Location: {to}\r\n")).unwrap_or_default();
    format!("HTTP/1.1 {status}\r\n{location}Content-Length: 2\r\nConnection: close\r\n\r\nok")
}

fn caught(method: &str, url: String, body: Option<&str>) -> Caught {
    Caught {
        method: method.into(),
        url,
        body: body.map(str::to_owned),
        content_type: None,
    }
}

#[tokio::test]
async fn the_tabs_request_reaches_the_command_with_its_query() {
    let (port, seen) = command(vec![answer("200 OK", None)]).await;
    let callback = Callback { port, path: "/".into() };
    let reached = send(
        &callback,
        &caught("GET", format!("http://localhost:{port}/?code=abc&state=s"), None),
    )
    .await
    .expect("reached");
    assert_eq!(
        reached,
        Reached {
            status: 200,
            location: None
        }
    );
    assert_eq!(seen.lock().expect("seen")[0], "GET /?code=abc&state=s HTTP/1.1 | ");
}

#[tokio::test]
async fn a_redirect_on_the_callback_is_followed_and_one_off_the_machine_goes_to_the_tab() {
    let (port, seen) = command(vec![
        answer("302 Found", Some("/done")),
        answer("302 Found", Some("https://cloud.example/auth_success")),
    ])
    .await;
    let callback = Callback { port, path: "/".into() };
    let reached = send(
        &callback,
        &caught("POST", format!("http://127.0.0.1:{port}/cb"), Some("code=xyz")),
    )
    .await
    .expect("reached");
    assert_eq!(
        reached,
        Reached {
            status: 302,
            location: Some("https://cloud.example/auth_success".into())
        }
    );
    let seen = seen.lock().expect("seen");
    assert_eq!(seen[0], "POST /cb HTTP/1.1 | code=xyz");
    assert_eq!(seen[1], "GET /done HTTP/1.1 | ");
}

#[tokio::test]
async fn only_the_callbacks_address_and_method_go() {
    let callback = Callback {
        port: 9,
        path: "/callback".into(),
    };
    for (method, url) in [
        ("GET", "http://localhost:10/callback?code=c"),
        ("GET", "http://localhost:9/elsewhere"),
        ("GET", "http://evil.example:9/callback"),
        ("DELETE", "http://localhost:9/callback"),
    ] {
        assert!(
            send(&callback, &caught(method, url.into(), None)).await.is_err(),
            "{method} {url}"
        );
    }
}

#[tokio::test]
async fn a_command_that_stopped_listening_is_said() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        listener.local_addr().expect("its address").port()
    };
    let callback = Callback { port, path: "/".into() };
    let error = send(
        &callback,
        &caught("GET", format!("http://localhost:{port}/?code=c"), None),
    )
    .await
    .expect_err("nobody listens");
    assert!(error.contains("stopped listening"), "{error}");
}
