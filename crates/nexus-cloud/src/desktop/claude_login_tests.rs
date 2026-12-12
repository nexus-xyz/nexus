//! Claude Code's own sign-in on a machine, against a fake `claude` on this computer ([`Target::Local`]): the link it
//! prints, the code it reads, and the status it reports. No network and no real Claude Code.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_remote::ssh::Target;
use serde_json::json;

use super::claude_login::{ClaudeOnMachine, Login, Report, Said, code_refused, parse_line, parse_status, status};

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

/// [`Target::Local`] with a stand-in `claude` in `dir/bin` that runs `body`, and [`CODE`]'s file in `code_file`. The
/// stand-in comes first; the real `PATH` follows, so `sh` and the tools the sign-in's script uses are there.
fn fake_claude(dir: &Path, body: &str, code_file: &Path) -> Target {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    nexus_workbench::process::write_fake_script(&bin.join("claude"), &format!("#!{}\n{body}\n", sh_program()));
    let system = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
    Target::Local {
        env: vec![
            ("PATH".into(), format!("{}:{system}", bin.display())),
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

/// [`target`] with one more variable set.
fn with_env(target: Target, key: &str, value: &str) -> Target {
    match target {
        Target::Local { mut env } => {
            env.push((key.into(), value.into()));
            Target::Local { env }
        }
        other => other,
    }
}

/// Waits for `path` to hold something.
async fn until_file(path: &Path) -> String {
    for _ in 0..500 {
        if let Ok(text) = std::fs::read_to_string(path)
            && !text.trim().is_empty()
        {
            return text;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {}", path.display());
}

/// Whether `pid` still runs here.
fn alive(pid: &str) -> bool {
    nexus_workbench::process::command("kill")
        .args(["-0", pid.trim()])
        .output()
        .is_ok_and(|out| out.status.success())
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

/// The sign-in never ends: it stops at its deadline with Claude's own last line when it said one, else with the
/// fixed text.
#[tokio::test]
async fn a_sign_in_that_takes_too_long_says_claudes_last_line() {
    let dir = Scratch::new("expired-line");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login")
    printf 'Paste code here if prompted > '
    echo "Waiting for Anthropic to answer…"
    while :; do sleep 1; done
    ;;
esac"#,
            &dir.path().join("code"),
        ),
        "NEXUS_CLAUDE_LOGIN_LIMIT",
        "3",
    );
    let (seen, report) = collect();
    Login::start(&target)
        .expect("the sign-in starts")
        .run(&target, Duration::from_millis(300), report)
        .await;
    assert_eq!(read(&seen), [Report::Failed("Waiting for Anthropic to answer…".into())]);
}

/// Claude's own words for a code it will not take, and nothing else is one.
#[test]
fn reads_claudes_refusal_of_a_code() {
    assert!(code_refused(
        "That doesn't look like the full code. Copy all of it, including the # in the middle."
    ));
    assert!(code_refused(
        "OAuth error: Invalid code. Please make sure the full code was copied"
    ));
    assert!(code_refused("The code has expired. Please try again."));
    assert!(!code_refused("Opening browser to sign in…"));
    assert!(!code_refused("Paste code here if prompted >"));
}

/// A code Claude refuses ends the sign-in at once, with Claude's line.
#[tokio::test]
async fn a_wrong_code_ends_the_sign_in() {
    let dir = Scratch::new("wrong-code");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login")
    printf 'Paste code here if prompted > '
    read -r code
    echo "OAuth error: Invalid code. Try again."
    while :; do sleep 1; done
    ;;
esac"#,
            &dir.path().join("code"),
        ),
        "NEXUS_CLAUDE_LOGIN_LIMIT",
        "3",
    );
    let mut login = Login::start(&target).expect("the sign-in starts");
    let input = login.code_input().expect("its stdin");
    let run_target = target.clone();
    let started = std::time::Instant::now();
    let run = tokio::spawn(async move {
        let (seen, report) = collect();
        login.run(&run_target, Duration::from_secs(30), report).await;
        read(&seen)
    });
    input.send(CODE.into()).await.expect("the code goes");
    let seen = run.await.expect("the run");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the wrong code waited for the deadline: {:?}",
        started.elapsed()
    );
    assert_eq!(seen, [Report::Failed("OAuth error: Invalid code. Try again.".into())]);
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

/// A signed-out machine answers with a usable status even though Claude exits 1.
#[tokio::test]
async fn a_signed_out_machine_still_answers() {
    let dir = Scratch::new("signed-out");
    let target = fake_claude(
        dir.path(),
        r#"case "$1 $2" in
  "auth status") echo '{"loggedIn":false,"authMethod":"none"}'; exit 1 ;;
esac"#,
        &dir.path().join("code"),
    );
    assert_eq!(status(&target).await, Ok(ClaudeOnMachine::default()));
}

/// Output that is not JSON is the only error: Claude said nothing useful.
#[tokio::test]
async fn a_machine_that_does_not_answer_is_an_error() {
    let dir = Scratch::new("no-answer");
    let target = fake_claude(
        dir.path(),
        r#"case "$1 $2" in
  "auth status") echo 'claude: command not found'; exit 127 ;;
esac"#,
        &dir.path().join("code"),
    );
    assert!(status(&target).await.is_err());
}

/// A `CLAUDE_CONFIG_DIR` in the machine's environment does not move the sign-in's folder: the host reads
/// `$HOME/.claude/.credentials.json`.
#[tokio::test]
async fn the_status_ignores_a_claude_config_dir_from_the_machine() {
    let dir = Scratch::new("status-config-dir");
    let seen = dir.path().join("seen");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth status") printf '%s' "${CLAUDE_CONFIG_DIR-unset}" > "$CODE_FILE"; echo '{"loggedIn":false}' ;;
esac"#,
            &seen,
        ),
        "CLAUDE_CONFIG_DIR",
        &dir.path().join("elsewhere").display().to_string(),
    );
    assert_eq!(status(&target).await, Ok(ClaudeOnMachine::default()));
    assert_eq!(std::fs::read_to_string(&seen).unwrap_or_default(), "unset");
}

/// The sign-in writes `$HOME/.claude/.credentials.json` too, whatever the machine's environment says.
#[tokio::test]
async fn the_sign_in_ignores_a_claude_config_dir_from_the_machine() {
    let dir = Scratch::new("login-config-dir");
    let seen = dir.path().join("seen");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login") printf '%s' "${CLAUDE_CONFIG_DIR-unset}" > "$CODE_FILE" ;;
  "auth status") echo 'not json' ;;
esac"#,
            &seen,
        ),
        "CLAUDE_CONFIG_DIR",
        &dir.path().join("elsewhere").display().to_string(),
    );
    let (_, report) = collect();
    Login::start(&target)
        .expect("the sign-in starts")
        .run(&target, Duration::from_secs(10), report)
        .await;
    assert_eq!(std::fs::read_to_string(&seen).unwrap_or_default(), "unset");
}

/// A sign-in ends when its window closes: the script stops the login itself, not only the local ssh.
#[tokio::test]
async fn a_sign_in_ends_when_its_window_closes() {
    let dir = Scratch::new("window");
    let pid_file = dir.path().join("pid");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login")
    printf 'Paste code here if prompted > '
    echo $$ > "$CODE_FILE"
    while :; do sleep 1; done
    ;;
esac"#,
            &pid_file,
        ),
        "NEXUS_CLAUDE_LOGIN_GRACE",
        "1",
    );
    let mut login = Login::start(&target).expect("the sign-in starts");
    let stdin = login.code_input().expect("its stdin");
    let pid = until_file(&pid_file).await;
    drop(stdin);
    let started = std::time::Instant::now();
    let (seen, report) = collect();
    login.run(&target, Duration::from_secs(5), report).await;
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the login outlived its window: {:?}",
        started.elapsed()
    );
    assert!(!alive(&pid), "the login still runs on the machine");
    assert_eq!(read(&seen), [Report::Failed("Claude's sign-in did not finish.".into())]);
}

/// The login ends at the remote deadline even when its stdin stays open.
#[tokio::test]
async fn a_sign_in_ends_at_the_remote_deadline() {
    let dir = Scratch::new("remote-deadline");
    let pid_file = dir.path().join("pid");
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login")
    printf 'Paste code here if prompted > '
    echo $$ > "$CODE_FILE"
    while :; do sleep 1; done
    ;;
esac"#,
            &pid_file,
        ),
        "NEXUS_CLAUDE_LOGIN_LIMIT",
        "1",
    );
    let started = std::time::Instant::now();
    let (seen, report) = collect();
    Login::start(&target)
        .expect("the sign-in starts")
        .run(&target, Duration::from_secs(6), report)
        .await;
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the login ignored its deadline: {:?}",
        started.elapsed()
    );
    let pid = until_file(&pid_file).await;
    assert!(!alive(&pid), "the login still runs on the machine");
    assert!(matches!(read(&seen).as_slice(), [Report::Failed(_)]));
}

#[tokio::test]
async fn a_link_is_reported_once_then_the_machine_says_done() {
    let dir = Scratch::new("done");
    let code_file = dir.path().join("code");
    let target = with_env(
        fake_claude(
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
        ),
        "NEXUS_CLAUDE_LOGIN_GRACE",
        "1",
    );
    let mut login = Login::start(&target).expect("the sign-in starts");
    let input = login.code_input().expect("its stdin");
    input.send(CODE.into()).await.expect("the code goes");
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
    let target = with_env(
        fake_claude(
            dir.path(),
            r#"case "$1 $2" in
  "auth login") printf 'Paste code here if prompted > '; read code ;;
esac"#,
            &dir.path().join("code"),
        ),
        "NEXUS_CLAUDE_LOGIN_LIMIT",
        "3",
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
