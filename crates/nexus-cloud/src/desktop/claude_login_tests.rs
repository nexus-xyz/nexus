//! Claude Code's own sign-in on a machine, against a fake `claude` on this computer ([`Target::Local`]): the link it
//! prints, the code it reads, and the status it reports. No network and no real Claude Code.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_remote::ssh::Target;
use serde_json::json;
use tokio::io::AsyncWriteExt;

use super::claude_login::{ClaudeOnMachine, Login, Report, Said, parse_line, parse_status};

const LINK: &str = "https://claude.ai/oauth/authorize?x=1";
const CODE: &str = "the-one-code";

/// A scratch folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("nexus-claude-login-{name}-{}", uuid::Uuid::new_v4().simple()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Scratch(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// [`Target::Local`] with a stand-in `claude` in `dir/bin` that runs `body`, and [`CODE`]'s file in `code_file`.
fn fake_claude(dir: &Path, body: &str, code_file: &Path) -> Target {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    nexus_workbench::process::write_fake_script(&bin.join("claude"), &format!("#!{}\n{body}\n", sh_program()));
    Target::Local {
        env: vec![
            ("PATH".into(), format!("{}:/usr/bin:/bin", bin.display())),
            ("CODE_FILE".into(), code_file.display().to_string()),
        ],
    }
}

/// The `sh` on `PATH` as an absolute path: the kernel runs the fake `claude` with it (`#!/bin/sh` is not everywhere).
fn sh_program() -> String {
    let out = nexus_workbench::process::command("sh")
        .args(["-c", "command -v sh"])
        .output()
        .expect("sh answers");
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(path.starts_with('/'), "no sh on PATH: {path}");
    path
}

/// The reports one run made, in order.
fn collect() -> (Arc<Mutex<Vec<Report>>>, impl Fn(Report) + Send + 'static) {
    let seen: Arc<Mutex<Vec<Report>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let report = move |report: Report| {
        if let Ok(mut seen) = sink.lock() {
            seen.push(report);
        }
    };
    (seen, report)
}

fn read(seen: &Arc<Mutex<Vec<Report>>>) -> Vec<Report> {
    seen.lock().map(|seen| seen.clone()).unwrap_or_default()
}

/// The machine's status is `claude auth status --json`, and nothing else reads as a sign-in.
#[test]
fn reads_the_machines_status() {
    assert_eq!(
        parse_status(r#"{"loggedIn":true,"authMethod":"claude.ai","email":"ada@example.com"}"#),
        ClaudeOnMachine {
            signed_in: true,
            email: Some("ada@example.com".into())
        }
    );
    assert_eq!(
        parse_status("\n  {\"loggedIn\":true,\"authMethod\":\"claude.ai\"}  \n"),
        ClaudeOnMachine {
            signed_in: true,
            email: None
        }
    );
    assert_eq!(
        parse_status(r#"{"loggedIn":false,"authMethod":"none"}"#),
        ClaudeOnMachine::default()
    );
    assert_eq!(
        parse_status("error: unknown command 'auth'"),
        ClaudeOnMachine::default()
    );
    // A signed-out answer keeps no email.
    assert_eq!(
        parse_status(r#"{"loggedIn":false,"email":"ada@example.com"}"#).email,
        None
    );
}

/// The link goes out only when it is on a sign-in host; Claude's prompt is not a line of its own, and an error after
/// it is kept for the failure.
#[test]
fn reads_the_sign_in_link_and_drops_the_rest() {
    assert_eq!(
        parse_line("If the browser didn't open, visit: https://claude.ai/oauth/authorize?x=1"),
        Some(Said::Link(LINK.into()))
    );
    assert_eq!(
        parse_line("\x1b[94mhttps://claude.com/cai/oauth/authorize?code=true\x1b[0m"),
        Some(Said::Link("https://claude.com/cai/oauth/authorize?code=true".into()))
    );
    assert_eq!(parse_line("Paste code here if prompted > "), None);
    assert_eq!(parse_line("\x1b[0m"), None);
    assert_eq!(
        parse_line("Paste code here if prompted > OAuth error: Invalid code"),
        Some(Said::Line("OAuth error: Invalid code".into()))
    );
    assert_eq!(parse_line("visit: https://evil.test/cai/oauth"), None);
}

#[tokio::test]
async fn a_link_is_reported_once_then_the_machine_says_done() {
    let dir = Scratch::new("done");
    let code_file = dir.path().join("code");
    let target = fake_claude(
        dir.path(),
        r#"case "$1 $2" in
  "auth login")
    echo "Opening browser to sign in…"
    echo "If the browser didn't open, visit: https://claude.ai/oauth/authorize?x=1"
    printf 'Paste code here if prompted > '
    read -r code
    printf '%s' "$code" > "$CODE_FILE"
    ;;
  "auth status") echo '{"loggedIn":true,"authMethod":"claude.ai","email":"ada@example.com"}' ;;
esac"#,
        &code_file,
    );
    let mut login = Login::start(&target).expect("the sign-in starts");
    let mut stdin = login.code_input().expect("its stdin");
    stdin
        .write_all(format!("{CODE}\n").as_bytes())
        .await
        .expect("the code goes");
    drop(stdin);
    let (seen, report) = collect();
    login.run(&target, Duration::from_secs(10), report).await;
    assert_eq!(
        read(&seen),
        [Report::Link(LINK.into()), Report::Done(Some("ada@example.com".into())),]
    );
    assert_eq!(std::fs::read_to_string(&code_file).unwrap_or_default().trim(), CODE);
    assert!(
        !format!("{:?}", read(&seen)).contains(CODE),
        "the code stays out of the events"
    );
}

/// A sign-in that never ends is cut at its deadline, and says so.
#[tokio::test]
async fn a_sign_in_that_takes_too_long_fails() {
    let dir = Scratch::new("expired");
    let target = fake_claude(
        dir.path(),
        r#"case "$1 $2" in
  "auth login") printf 'Paste code here if prompted > '; read code ;;
esac"#,
        &dir.path().join("code"),
    );
    let (seen, report) = collect();
    Login::start(&target)
        .expect("the sign-in starts")
        .run(&target, Duration::from_millis(300), report)
        .await;
    assert_eq!(read(&seen), [Report::Failed("The Claude sign-in expired.".into())]);
}

/// The events are the words the app reads (`cloud:claude`).
#[test]
fn the_payloads_are_the_contracts_words() {
    assert_eq!(
        Report::Link(LINK.into()).payload("bx_1"),
        json!({ "machine": "bx_1", "state": "link", "link": LINK })
    );
    assert_eq!(
        Report::Done(Some("ada@example.com".into())).payload("bx_1"),
        json!({ "machine": "bx_1", "state": "done", "email": "ada@example.com" })
    );
    assert_eq!(
        Report::Done(None).payload("bx_1"),
        json!({ "machine": "bx_1", "state": "done" })
    );
    assert_eq!(
        Report::Failed("Claude did not finish the sign-in.".into()).payload("bx_1"),
        json!({ "machine": "bx_1", "state": "failed", "error": "Claude did not finish the sign-in." })
    );
}
