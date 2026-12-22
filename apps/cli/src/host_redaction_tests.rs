use serde_json::json;

use super::*;

#[test]
fn with_no_host_the_write_is_refused() {
    let dir = std::env::temp_dir().join(format!("nexus-red-none-{}", uuid::Uuid::new_v4().simple()));
    assert_eq!(redact(&dir, json!({"body": "x"})), Err(UNAVAILABLE));
}

/// On Windows the CLI reaches the host's named pipe, as `run/host.pipe` names it, and gets the body back redacted.
#[cfg(windows)]
#[test]
fn on_windows_the_host_redacts_over_its_named_pipe() {
    use futures::{SinkExt as _, StreamExt as _};
    use tokio_tungstenite::tungstenite::{self, Message};

    const TOKEN: &str = "host-token-for-the-test-0123456789abcdef";
    let dir = std::env::temp_dir().join(format!("nexus-red-pipe-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(dir.join("run")).expect("run folder");
    std::fs::write(dir.join("token"), TOKEN).expect("token");
    let name = format!(r"\\.\pipe\nexus-cli-red-{}", uuid::Uuid::new_v4().simple());
    std::fs::write(dir.join("run").join("host.pipe"), format!("{name}\n")).expect("pipe file");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let server = runtime.block_on(async {
        tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .expect("the pipe")
    });
    let host = std::thread::spawn(move || {
        runtime.block_on(async move {
            server.connect().await.expect("a client");
            let mut ws = tokio_tungstenite::accept_async(server).await.expect("upgrade");
            async fn next<S: futures::Stream<Item = tungstenite::Result<Message>> + Unpin>(ws: &mut S) -> Value {
                loop {
                    if let Some(Ok(Message::Text(text))) = ws.next().await {
                        return serde_json::from_str(text.as_str()).expect("JSON");
                    }
                }
            }
            assert_eq!(next(&mut ws).await["hello"]["token"], TOKEN);
            let hello = json!({"hello": {"protocol": nexus_workbench::api::PROTOCOL}});
            ws.send(Message::text(hello.to_string())).await.expect("hello");
            let request = next(&mut ws).await;
            assert_eq!(request["call"], "host_redact_mcp_body");
            let pushed = json!({"event": "wb:event", "payload": {}});
            ws.send(Message::text(pushed.to_string())).await.expect("push");
            let redacted: Value =
                serde_json::from_str(&request["args"].to_string().replace("ghp_secret", "[redacted]")).expect("JSON");
            let reply = json!({"id": request["id"], "ok": redacted});
            ws.send(Message::text(reply.to_string())).await.expect("reply");
            while ws.next().await.is_some_and(|read| read.is_ok()) {}
        });
    });
    assert_eq!(
        redact(&dir, json!({"body": "Use ghp_secret"})),
        Ok(json!({"body": "Use [redacted]"}))
    );
    host.join().expect("the stand-in host");
    let _ = std::fs::remove_dir_all(dir);
}
