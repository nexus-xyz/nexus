use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_workbench::event::{Decision, WbEvent};
use nexus_workbench::session_sync::control::Action;
use serde_json::{Value, json};

use super::*;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

fn temp() -> PathBuf {
    // Short, so the socket's path fits its limit: macOS's own temporary folder is long.
    let dir = Path::new("/tmp").join(format!("ncr-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn wait_for<T>(mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn only_a_tui_run_gets_phone_control() {
    assert!(starts_tui(&args(&[])));
    assert!(starts_tui(&args(&["fix the tests"])));
    assert!(starts_tui(&args(&[
        "--session-id",
        "doctor",
        "--model",
        "opus",
        "hello"
    ])));
    assert!(starts_tui(&args(&["--resume", "--add-dir", "a", "b", "--verbose"])));
    assert!(starts_tui(&args(&["--mcp-config", "{}", "--", "mcp"])));
    assert!(starts_tui(&args(&["--model=opus", "-c"])));
    assert!(!starts_tui(&args(&["-p", "hello"])));
    assert!(!starts_tui(&args(&["--session-id", "x", "--print", "hello"])));
    assert!(!starts_tui(&args(&["--output-format=json", "hi"])));
    assert!(!starts_tui(&args(&["--version"])));
    assert!(!starts_tui(&args(&["mcp", "list"])));
    assert!(!starts_tui(&args(&["--append-system-prompt", "be brief", "doctor"])));
    assert!(!starts_tui(&args(&["--bg", "hello"])));
}

#[test]
fn a_run_with_its_own_settings_keeps_them() {
    assert!(own_settings(&args(&["--settings", "my.json"])));
    assert!(own_settings(&args(&["--settings={}"])));
    assert!(!own_settings(&args(&["--setting-sources", "user"])));
    assert!(!own_settings(&args(&["--", "--settings"])));
}

#[test]
fn the_settings_add_the_run_s_hooks() {
    let settings = hook::settings(Path::new("/opt/it's/nexus"), Path::new("/run/c.sock"));
    let command = "'/opt/it'\\''s/nexus' __claude_hook '/run/c.sock'";
    for event in [
        "PermissionRequest",
        "SessionStart",
        "UserPromptSubmit",
        "Stop",
        "StopFailure",
    ] {
        let hooks = &settings["hooks"][event][0]["hooks"][0];
        assert_eq!(hooks["type"], "command", "{event}");
        assert_eq!(hooks["command"], command, "{event}");
    }
    assert_eq!(settings["hooks"]["PermissionRequest"][0]["matcher"], "*");
    assert!(settings["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"].as_u64() > Some(3600));
    // `sh` reads the quoted words back as they were.
    let words = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("printf '%s\\n' {command}")])
        .output()
        .expect("sh");
    assert_eq!(
        String::from_utf8_lossy(&words.stdout),
        "/opt/it's/nexus\n__claude_hook\n/run/c.sock\n"
    );
}

#[test]
fn the_hook_fails_open_without_the_run() {
    let input = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {}}).to_string();
    assert_eq!(hook::ask(Path::new("/nonexistent/nexus.sock"), &input), None);
    assert_eq!(hook::ask(Path::new("/nonexistent/nexus.sock"), "not json"), None);
    assert_eq!(hook::serve(&[]), 0);
}

#[test]
fn hooks_reach_the_run_over_its_socket_and_the_phone_answers() {
    let dir = temp();
    let host = Host::start(Path::new("/usr/local/bin/nexus"), &dir).expect("host");
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    let control = host.control();
    control.attach_events(tx);
    let args = host.args(&args(&["hello"]));
    assert_eq!(args[0], "--settings");
    let settings: Value = serde_json::from_slice(&std::fs::read(&args[1]).expect("settings")).expect("json");
    let command = settings["hooks"]["Stop"][0]["hooks"][0]["command"]
        .as_str()
        .expect("command");
    assert!(command.ends_with(&format!("'{}'", host.socket.display())), "{command}");
    assert_eq!(&args[2..], ["hello"]);

    let socket = host.socket.clone();
    let quick = json!({"hook_event_name": "UserPromptSubmit", "prompt": "go"}).to_string();
    assert_eq!(hook::ask(&socket, &quick), None, "nothing to print");

    let asking = std::thread::spawn(move || {
        let input = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash",
            "tool_input": {"command": "npm test"}});
        hook::ask(&socket, &input.to_string())
    });
    let id = wait_for(|| match events.try_recv() {
        Ok(WbEvent::Approval { request_id, .. }) => Some(request_id),
        _ => None,
    });
    control
        .run(Action::Approve {
            request_id: id,
            decision: Decision::Allow,
            message: None,
            answers: None,
        })
        .expect("allowed");
    let printed = asking.join().expect("hook").expect("an answer");
    assert_eq!(
        serde_json::from_str::<Value>(&printed).expect("json"),
        json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}})
    );
    let (socket, settings) = (host.socket.clone(), PathBuf::from(&args[1]));
    drop(host);
    assert!(
        !socket.exists() && !settings.exists(),
        "the run removes its socket and settings"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_waiting_hook_prints_nothing_when_the_run_ends_and_its_approval_expires() {
    let dir = temp();
    let host = Host::start(Path::new("/usr/local/bin/nexus"), &dir).expect("host");
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    host.control().attach_events(tx);
    let socket = host.socket.clone();
    let asking = std::thread::spawn(move || {
        let input = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {}});
        hook::ask(&socket, &input.to_string())
    });
    wait_for(|| matches!(events.try_recv(), Ok(WbEvent::Approval { .. })).then_some(()));
    drop(host);
    assert_eq!(
        asking.join().expect("hook"),
        None,
        "Claude Code asks in the terminal as usual"
    );
    assert!(matches!(
        events.try_recv(),
        Ok(WbEvent::ApprovalResolved {
            decision: Decision::Expired,
            ..
        })
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_hook_claude_code_ended_expires_its_approval() {
    let dir = temp();
    let host = Host::start(Path::new("/usr/local/bin/nexus"), &dir).expect("host");
    let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
    host.control().attach_events(tx);
    let mut stream = UnixStream::connect(&host.socket).expect("connect");
    let input = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {}});
    stream.write_all(format!("{input}\n").as_bytes()).expect("write");
    wait_for(|| matches!(events.try_recv(), Ok(WbEvent::Approval { .. })).then_some(()));
    drop(stream);
    wait_for(|| {
        matches!(
            events.try_recv(),
            Ok(WbEvent::ApprovalResolved {
                decision: Decision::Expired,
                ..
            })
        )
        .then_some(())
    });
    let _ = std::fs::remove_dir_all(&dir);
}
