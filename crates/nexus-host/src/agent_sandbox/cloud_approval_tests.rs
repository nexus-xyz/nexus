#[cfg(unix)]
use std::io::{Read, Write};
#[cfg(unix)]
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use futures::StreamExt;
use nexus_workbench::cloud_approval::{self, Event, Request};

use super::*;

const ROLE: &str = "NEXUS_TEST_CLOUD_APPROVAL_ROLE";
#[cfg(unix)]
const TEST: &str = "agent_sandbox::cloud_approval_tests::cloud_approval_keeps_the_pty_and_localhost_callback";
#[cfg(unix)]
const LINK: &str = "https://claude.com/cai/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A";
#[cfg(target_os = "linux")]
const CANCEL_TEST: &str = "agent_sandbox::cloud_approval_tests::cancelling_cloud_approval_removes_the_browser_folder";
#[cfg(unix)]
const FIXTURE_TOKEN: &str = "sk-ant-oat01-0000000000000000000000000000000000000000";
const WAIT: Duration = Duration::from_secs(60);

fn run_desktop(test: &str) {
    let home = tempfile::tempdir().expect("fixture home");
    let output = nexus_workbench::process::command(std::env::current_exe().expect("test executable"))
        .args(["--exact", test, "--nocapture"])
        .env(ROLE, "desktop")
        .env("HOME", home.path())
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env(policy::FLAG, "1")
        .output()
        .expect("isolated Desktop fixture");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.lines().any(|line| line == "running 1 test"),
        "expected one passing Desktop fixture. {stdout} {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn cloud_approval_keeps_the_pty_and_localhost_callback() {
    match std::env::var(ROLE).as_deref() {
        Ok("callback") => callback(),
        Ok("desktop") => desktop(false),
        _ => run_desktop(TEST),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn cancelling_cloud_approval_removes_the_browser_folder() {
    if std::env::var(ROLE).as_deref() == Ok("desktop") {
        desktop(true);
    } else {
        run_desktop(CANCEL_TEST);
    }
}

#[cfg(windows)]
#[test]
fn cloud_approval_does_not_start_with_the_windows_sandbox_on() {
    const TEST: &str = "agent_sandbox::cloud_approval_tests::cloud_approval_does_not_start_with_the_windows_sandbox_on";
    const MARKER: &str = "NEXUS_TEST_CLOUD_APPROVAL_STARTED";
    if let Some(marker) = std::env::var_os(MARKER) {
        std::fs::write(marker, "started").expect("record that the fixture started");
        return;
    }
    if std::env::var(ROLE).as_deref() != Ok("desktop") {
        return run_desktop(TEST);
    }
    nexus_workbench::agent_sandbox::install(wrap, classify);
    let home = places().home.expect("fixture home");
    let marker = home.join("started");
    let mut env: std::collections::HashMap<_, _> = std::env::vars().collect();
    env.insert(MARKER.into(), marker.to_string_lossy().into_owned());
    let (_approval, mut events) = cloud_approval::start(Request {
        program: std::env::current_exe().expect("test executable"),
        program_args: vec!["--exact".into(), TEST.into()],
        env,
        cwd: home,
        deadline: WAIT,
    });
    assert_eq!(
        futures::executor::block_on(events.next()),
        Some(Event::Ended(cloud_approval::End::NotStarted(
            "Cloud approval is unavailable on Windows while the agent sandbox is on.".into()
        )))
    );
    assert!(!marker.exists(), "approval ran outside the sandbox");
}

#[cfg(unix)]
fn desktop(cancel: bool) {
    #[cfg(target_os = "linux")]
    if trusted_executables(BWRAP_PATHS.map(Path::new)).next().is_none() {
        eprintln!("Sandbox test skipped. No bubblewrap at a trusted system path.");
        return;
    }
    nexus_workbench::agent_sandbox::install(wrap, classify);
    let home = places().home.expect("fixture home");
    std::fs::create_dir(home.join(".nexus")).expect("create protected folder");
    std::fs::write(home.join(".nexus/approval-fixture"), b"protected").expect("write protected file");
    // Claude's own macOS setting must not leave the setup-token process outside Desktop's sandbox.
    std::fs::create_dir(home.join(".claude")).expect("create Claude settings folder");
    std::fs::write(home.join(".claude/settings.json"), r#"{"sandbox":{"enabled":true}}"#)
        .expect("enable Claude's own sandbox");
    let data = nexus_workbench::accounts::desktop_data_dir(Some(&home), &|_| None).expect("fixture data folder");
    let account = data
        .join("accounts")
        .join(SessionAgent::Claude.as_str())
        .join("named-account");
    std::fs::create_dir_all(&account).expect("create account folder");
    let program = home.join("claude");
    nexus_workbench::process::write_fake_script(
        &program,
        r#"#!/bin/sh
if [ "$1" = --settings ]; then
    shift 2
fi
test "$1" = setup-token && test -t 0 && exec "$FIXTURE" --exact "$FIXTURE_TEST" --nocapture
"#,
    );
    let (approval, mut events) = cloud_approval::start(Request {
        program,
        program_args: Vec::new(),
        env: [
            (ROLE.into(), "callback".into()),
            ("HOME".into(), home.to_string_lossy().into_owned()),
            ("CLAUDE_CONFIG_DIR".into(), account.to_string_lossy().into_owned()),
            (
                "FIXTURE".into(),
                std::env::current_exe()
                    .expect("test executable")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ("FIXTURE_TEST".into(), TEST.into()),
        ]
        .into(),
        cwd: home,
        deadline: WAIT,
    });
    let first = futures::executor::block_on(events.next());
    #[cfg(target_os = "linux")]
    let (link, browser_dir) = {
        let Some(Event::OpenBrowser(link)) = first else {
            panic!("expected the sandboxed CLI to ask Desktop to open the approval page, got {first:?}");
        };
        let dir = PathBuf::from(std::fs::read_to_string(account.join("browser-dir")).expect("browser folder"));
        assert!(dir.is_dir());
        (link, dir)
    };
    #[cfg(target_os = "macos")]
    let Some(Event::Link(link)) = first else {
        panic!("expected approval link, got {first:?}");
    };
    if cancel {
        approval.cancel();
        assert_eq!(
            futures::executor::block_on(events.next()),
            Some(Event::Ended(cloud_approval::End::Cancelled)),
        );
        #[cfg(target_os = "linux")]
        assert!(!browser_dir.exists());
        return;
    }
    let port = link
        .strip_prefix(LINK)
        .and_then(|rest| rest.strip_suffix("%2Fcallback"))
        .expect("fixture approval URL")
        .parse()
        .expect("callback port");
    let mut connection =
        TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), WAIT).expect("connect from outside the sandbox");
    connection.set_read_timeout(Some(WAIT)).expect("bound callback read");
    connection.write_all(b"ping").expect("send callback");
    let mut response = [0; 4];
    connection.read_exact(&mut response).expect("read callback result");
    assert_eq!(&response, b"pong");
    assert_eq!(
        std::fs::read(account.join("callback")).expect("named account result"),
        b"ping"
    );
    assert_eq!(
        futures::executor::block_on(events.next()),
        Some(Event::Approved(FIXTURE_TOKEN.into())),
        "the result of the callback arrives through the PTY"
    );
    assert_eq!(connection.read(&mut response).expect("callback closed on approval"), 0);
    #[cfg(target_os = "linux")]
    assert!(!browser_dir.exists());
    drop(approval);
}

#[cfg(unix)]
fn callback() {
    let home = places().home.expect("fixture home");
    assert!(std::fs::read(home.join(".nexus/approval-fixture")).is_err());
    let account = PathBuf::from(std::env::var_os("CLAUDE_CONFIG_DIR").expect("named account environment"));
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listen on localhost inside the sandbox");
    let port = listener.local_addr().expect("callback address").port();
    let link = format!("{LINK}{port}%2Fcallback");
    #[cfg(target_os = "linux")]
    {
        let browser = PathBuf::from(std::env::var_os("BROWSER").expect("browser helper"));
        let dir = browser.parent().expect("browser helper folder");
        std::fs::write(account.join("browser-dir"), dir.as_os_str().as_encoded_bytes()).expect("record browser folder");
        assert!(
            nexus_workbench::process::command(&browser)
                .arg(&link)
                .status()
                .expect("start browser helper")
                .success(),
            "capture browser request"
        );
    }
    #[cfg(target_os = "macos")]
    println!("{link}");
    // The approval's deadline ends this process if Desktop cannot connect.
    let (mut connection, _) = listener.accept().expect("accept outside callback");
    let mut request = [0; 4];
    connection.read_exact(&mut request).expect("read callback request");
    std::fs::write(account.join("callback"), request).expect("write to the named account");
    connection.write_all(b"pong").expect("reply to the caller");
    println!("{FIXTURE_TOKEN}");
    // Keep the approval screen open until Desktop reads the result and stops the process.
    let _ = connection.read(&mut request);
}
