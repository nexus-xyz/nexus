use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;
use crate::{Capture, Captured};

#[test]
fn the_app_wins_then_a_running_service_then_one_to_start() {
    let binary = PathBuf::from("nexus-desktop-gpui");
    // The app answers: as before, whatever else runs.
    assert_eq!(way(true, true, true, true, Some(binary.clone())), Way::App);
    // No data folder to find the service in: the app's own answer says why.
    assert_eq!(way(false, false, false, false, Some(binary.clone())), Way::App);
    // The service runs the sessions (it holds the store too).
    assert_eq!(way(false, true, true, true, None), Way::Service);
    // The app holds the sessions itself (its outside access off): its answer, never a second owner.
    assert_eq!(way(false, true, false, true, Some(binary.clone())), Way::App);
    // Nothing runs: start the service from the installed app, or say that nothing is installed.
    assert_eq!(way(false, true, false, false, Some(binary.clone())), Way::Start(binary));
    assert_eq!(way(false, true, false, false, None), Way::NotInstalled);
}

/// A service the CLI starts gets the folders the person chose in the app's Settings, as the app passes them.
#[test]
fn a_started_service_gets_the_worktree_folders_from_the_apps_settings() {
    let settings = r#"{"gateway": "g", "worktreesDir": "/w", "reviewsDir": "  "}"#;
    assert_eq!(folder_flags(settings), [("--worktrees", "/w".to_string())]);
    let both = r#"{"worktreesDir": "/w", "reviewsDir": "/r"}"#;
    assert_eq!(
        folder_flags(both),
        [("--worktrees", "/w".to_string()), ("--reviews", "/r".to_string())]
    );
    // Unset or unreadable: the service's own defaults.
    assert!(folder_flags("{}").is_empty());
    assert!(folder_flags("").is_empty());

    let dir = std::env::temp_dir().join(format!("nexus-cli-set-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("temporary folder");
    let capture = Capture::default();
    let place = Place::here(&context(&dir, &capture)).expect("the app's data folder");
    let expected = if cfg!(any(target_os = "macos", windows)) {
        place.data.join("settings.json")
    } else {
        dir.join(".config").join(APP_ID).join("settings.json")
    };
    assert_eq!(place.settings, Some(expected));
    let _ = std::fs::remove_dir_all(dir);
}

const TOKEN: &str = "0123456789abcdef0123456789abcdef-service";

fn context(dir: &Path, capture: &Capture) -> Context {
    let home = dir.display().to_string();
    let env = ["HOME", "USERPROFILE", "APPDATA", "XDG_DATA_HOME"]
        .into_iter()
        .map(|name| (name.to_string(), home.clone()))
        // No app listens there.
        .chain([(
            "NEXUS_DESKTOP_SOCKET".to_string(),
            dir.join("no-app.sock").display().to_string(),
        )])
        .collect::<HashMap<_, _>>();
    Context {
        config_path: dir.join("config.json"),
        io: Box::new(capture.clone()),
        color: false,
        env,
        poll_ms: Some(0),
        hostname: None,
        cwd: dir.to_path_buf(),
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    }
}

#[cfg(unix)]
fn listen(place: &Place) -> impl FnMut() -> Stream + Send + use<> {
    let listener = std::os::unix::net::UnixListener::bind(&place.socket).expect("bind the service's socket");
    move || listener.accept().expect("accept").0
}

#[cfg(not(unix))]
fn listen(place: &Place) -> impl FnMut() -> Stream + Send + use<> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind a loopback port");
    let port = listener.local_addr().expect("port").port();
    std::fs::write(place.data.join("run").join("host.port"), format!("{port}\n")).expect("port file");
    move || -> Stream { Box::new(listener.accept().expect("accept").0) }
}

/// On Windows the CLI opens the service's named pipe, as `run/host.pipe` names it, and says hello with the token.
#[cfg(not(unix))]
#[test]
fn on_windows_the_cli_reaches_the_service_over_its_named_pipe() {
    use futures::{SinkExt as _, StreamExt as _};
    let dir = std::env::temp_dir().join(format!("nexus-cli-pipe-{}", uuid::Uuid::new_v4().simple()));
    let place = Place {
        data: dir.clone(),
        socket: dir.join("unused.sock"),
        settings: None,
    };
    std::fs::create_dir_all(place.data.join("run")).expect("run folder");
    std::fs::write(place.data.join("token"), TOKEN).expect("token");
    let name = format!(r"\\.\pipe\nexus-cli-test-{}", uuid::Uuid::new_v4().simple());
    std::fs::write(place.data.join("run").join("host.pipe"), format!("{name}\n")).expect("pipe file");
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
    let service = std::thread::spawn(move || {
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
            let hello = json!({"hello": {"version": "test", "protocol": nexus_workbench::api::PROTOCOL}});
            ws.send(Message::text(hello.to_string())).await.expect("hello");
            let request = next(&mut ws).await;
            let reply = json!({"id": request["id"], "ok": {"sessions": [], "name": request["args"]["name"]}});
            ws.send(Message::text(reply.to_string())).await.expect("reply");
            while ws.next().await.is_some_and(|read| read.is_ok()) {}
        });
    });
    let answer = place.call("list_sessions", &json!({}), Duration::from_secs(20));
    assert_eq!(answer, Ok(json!({"sessions": [], "name": "list_sessions"})));
    service.join().expect("the stand-in service");
    let _ = std::fs::remove_dir_all(dir);
}

fn json_of(socket: &mut tungstenite::WebSocket<Stream>) -> Value {
    loop {
        if let Message::Text(text) = socket.read().expect("a message") {
            return serde_json::from_str(text.as_str()).expect("JSON");
        }
    }
}

/// A stand-in for the app's service: it checks the hello's token, pushes an event first, and answers each
/// `host_sessions_tool` call as the app's tools would.
fn stand_in(place: &Place, connections: usize) -> (std::thread::JoinHandle<()>, Arc<Mutex<Vec<Value>>>) {
    let mut accept = listen(place);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let thread = std::thread::spawn(move || {
        for _ in 0..connections {
            let mut socket = tungstenite::accept(accept()).expect("upgrade");
            assert_eq!(json_of(&mut socket)["hello"]["token"], TOKEN);
            let hello =
                json!({"hello": {"version": "test", "protocol": nexus_workbench::api::PROTOCOL, "machine": "m"}});
            socket.send(Message::text(hello.to_string())).expect("hello");
            socket
                .send(Message::text(json!({"event": "wb:event", "payload": {}}).to_string()))
                .expect("push");
            let request = json_of(&mut socket);
            assert_eq!(request["call"], TOOL_CALL);
            let (name, args) = (&request["args"]["name"], &request["args"]["arguments"]);
            seen.lock().expect("calls").push(request["args"].clone());
            let answer = match (name.as_str(), args["session_id"].as_str()) {
                (Some("list_sessions"), _) => json!({"ok": {"sessions": [
                    {"id": "t_1", "title": "Fix the build", "status": "idle", "project": {"name": "nexus"}}
                ]}}),
                (Some("start_session"), _) => json!({"ok": {"id": "t_2", "title": args["prompt"]}}),
                (Some("send_message" | "stop_session"), Some("t_1")) => json!({"ok": {"sessionId": "t_1"}}),
                (_, word) => json!({"error": format!("No session {}.", word.unwrap_or_default())}),
            };
            let mut reply = answer;
            reply["id"] = request["id"].clone();
            socket.send(Message::text(reply.to_string())).expect("reply");
            while socket.read().is_ok() {}
        }
    });
    (thread, calls)
}

/// With the app closed, list, start, send and stop reach the running service with its token, and no access prompt.
#[test]
fn with_the_app_closed_the_commands_reach_the_running_service() {
    let dir = std::env::temp_dir().join(format!("nexus-cli-svc-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("temporary folder");
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = context(&dir, &capture);
    let place = Place::here(&ctx).expect("the app's data folder");
    std::fs::create_dir_all(place.data.join("run")).expect("run folder");
    std::fs::write(place.data.join("token"), TOKEN).expect("token");
    // The service runs: it holds its lock.
    let lock = std::fs::File::create(place.data.join("run").join("host.lock")).expect("lock file");
    lock.lock().expect("hold the lock");
    assert!(place.running());
    let (service, calls) = stand_in(&place, 5);

    let run = |argv: &[&str]| {
        capture.0.out.borrow_mut().clear();
        let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
        (crate::run_cli(&argv, &ctx), capture.0.out.borrow().join("\n"))
    };
    let (code, out) = run(&["sessions", "list"]);
    assert_eq!(code, 0, "{:?}", capture.0.err.borrow());
    assert!(out.contains("t_1") && out.contains("Fix the build"), "{out}");
    let folder = dir.display().to_string();
    let (code, out) = run(&["sessions", "start", "Fix it", "--project", &folder]);
    assert_eq!((code, out.lines().next()), (0, Some("Started t_2: Fix it")));
    assert_eq!(
        run(&["sessions", "send", "t_1", "Also the tests"]),
        (0, "Sent to t_1.".into())
    );
    assert_eq!(run(&["sessions", "stop", "t_1"]), (0, "Stopped t_1.".into()));
    assert_eq!(run(&["sessions", "stop", "t_9"]).0, 1);
    assert!(
        capture
            .0
            .err
            .borrow()
            .iter()
            .any(|line| line.contains("No session t_9."))
    );
    service.join().expect("the stand-in service");

    let calls = calls.lock().expect("calls");
    let names: Vec<&str> = calls.iter().filter_map(|call| call["name"].as_str()).collect();
    assert_eq!(
        names,
        [
            "list_sessions",
            "start_session",
            "send_message",
            "stop_session",
            "stop_session"
        ]
    );
    assert_eq!(calls[1]["arguments"]["project"], folder);
    assert_eq!(calls[2]["arguments"]["text"], "Also the tests");
    // Nothing asked the person for access, and no grant was saved.
    assert!(!capture.0.err.borrow().iter().any(|line| line.contains("Approve")));
    assert!(!dir.join("desktop-access.json").exists());
    drop(lock);
    let _ = std::fs::remove_dir_all(dir);
}

/// A socket left by an app that died: nobody listens on it, so the call goes to the running service, and nobody is
/// asked for access.
#[cfg(unix)]
#[test]
fn a_stale_app_socket_turns_to_the_running_service() {
    let dir = std::env::temp_dir().join(format!("nexus-cli-stale-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("temporary folder");
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = context(&dir, &capture);
    drop(std::os::unix::net::UnixListener::bind(dir.join("no-app.sock")).expect("bind the app's socket"));
    assert!(dir.join("no-app.sock").exists());
    let place = Place::here(&ctx).expect("the app's data folder");
    std::fs::create_dir_all(place.data.join("run")).expect("run folder");
    std::fs::write(place.data.join("token"), TOKEN).expect("token");
    let lock = std::fs::File::create(place.data.join("run").join("host.lock")).expect("lock file");
    lock.lock().expect("hold the lock");
    let (service, calls) = stand_in(&place, 1);

    let argv: Vec<String> = ["sessions", "list"].iter().map(|arg| arg.to_string()).collect();
    assert_eq!(crate::run_cli(&argv, &ctx), 0, "{:?}", capture.0.err.borrow());
    assert!(capture.0.out.borrow().join("\n").contains("Fix the build"));
    service.join().expect("the stand-in service");
    assert_eq!(calls.lock().expect("calls")[0]["name"], "list_sessions");
    assert!(!capture.0.err.borrow().iter().any(|line| line.contains("Approve")));
    drop(lock);
    let _ = std::fs::remove_dir_all(dir);
}
