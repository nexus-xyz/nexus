//! The person's shells when a newer app replaces the service.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::*;

/// What terminal `args` shows from its first kept byte, once `done` holds for it.
async fn shown(local: &LocalService, args: &Value, done: impl Fn(&str) -> bool) -> String {
    let access = local.start_and_locate().await.expect("the service");
    let stream = access.connect().await.expect("a connection");
    let opened = tokio_tungstenite::client_async("ws://localhost/", stream).await;
    let (mut socket, _) = opened.expect("a WebSocket");
    let mut args = args.clone();
    args["after"] = json!(0);
    let hello = json!({"hello": {"protocol": 2, "token": access.token}});
    for frame in [hello, json!({"id": 1, "call": "watchTerminal", "args": args})] {
        socket.send(Message::text(frame.to_string())).await.expect("sent");
    }
    let mut text = String::new();
    let read = async {
        while !done(&text) {
            let Message::Text(frame) = socket.next().await.expect("a frame").expect("a frame") else {
                continue;
            };
            let frame: Value = serde_json::from_str(&frame).expect("JSON");
            assert!(frame["error"].is_null(), "{frame}");
            if let Some(data) = frame["payload"]["data"].as_str() {
                text.push_str(&String::from_utf8_lossy(&STANDARD.decode(data).expect("base64")));
            }
        }
    };
    let read = tokio::time::timeout(Duration::from_secs(20), read).await;
    assert!(read.is_ok(), "it shows only {text:?}");
    text
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_comes_back_after_an_update_and_not_after_a_quit() {
    let root = common::root("closed-shells");
    let gateway = Gateway::start().await;
    let mut local = service(&root, &gateway.url, Duration::from_secs(600));
    local.env.retain(|(name, _)| name != "SHELL");
    local.env.push(("SHELL".into(), "/bin/sh".into()));
    let _ends = Ends(local.clone(), root.clone());
    local.start().await.expect("the service starts");
    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
    });
    let session = cli.call("wb_thread_create", start).await.expect("a session")["id"].clone();
    // An update waits until the turn ended.
    eventually("the turn's end", Duration::from_secs(20), async || {
        let status = cli.call("host_status", Value::Null).await.expect("status");
        (status["holds"] == json!([])).then_some(())
    })
    .await;

    let open = json!({"session": session, "cols": 80, "rows": 24, "idempotencyKey": "open"});
    let opened = call_v2(&local, "openTerminal", open).await;
    let terminal = json!({"session": session, "terminal": opened["ok"]["terminal"]["id"]});
    let types = async |key: &str, line: &str| {
        let mut args = terminal.clone();
        args["data"] = STANDARD.encode(line).into();
        args["idempotencyKey"] = key.into();
        assert_eq!(call_v2(&local, "writeTerminal", args).await["ok"], json!({}));
    };
    types("before", "held=1; echo before-$((40 + 2))\n").await;
    shown(&local, &terminal, |text| text.contains("before-42")).await;

    cli.call("host_reserve", json!({"for": "update"}))
        .await
        .expect("nothing holds it");
    cli.close();
    assert_eq!(local.stop().await, Ok(true));
    let kept = root.join("home").join(".nexus").join("shells");
    assert_eq!(files_with(&kept, &session.to_string()).len(), 1);
    // The service signs itself in first: until then nobody has the session.
    let listed =
        async || call_v2(&local, "listTerminals", json!({"session": session})).await["ok"]["terminals"].clone();
    let back = eventually("the session", Duration::from_secs(20), async || {
        listed().await.as_array().cloned()
    })
    .await;
    assert_eq!(back.len(), 1, "{back:?}");
    let text = shown(&local, &terminal, |text| text.contains("This is a new shell.")).await;
    assert!(text.contains("before-42"), "{text:?}");
    assert_eq!(std::fs::read_dir(&kept).expect("the folder").count(), 0);

    types("after", "echo after-${held:-none}\n").await;
    shown(&local, &terminal, |text| text.contains("after-none")).await;

    // The person's quit is a stop with no reservation.
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(std::fs::read_dir(&kept).expect("the folder").count(), 0);
}
