//! Exercise shared PTY launches with the desktop's sandbox launcher and synthetic files.

use super::*;
use futures::future::BoxFuture;
use nexus_workbench::event::{ThreadSummary, Usage};
use nexus_workbench::store::{Store, ThreadRecord};
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use serde_json::{Value, json};
use std::sync::Arc;

const WORKER: &str = "terminal-fixture-worker";
const ASK: &str = "terminal-fixture-approval";
const ERROR: &str = "terminal-fixture-error";

struct NoAgent;

impl Host for NoAgent {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, nexus_workbench::Result<Launch>> {
        panic!("the fixture only starts terminal processes")
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

fn workbench(folder: &Path) -> Workbench {
    let store = Store::in_memory().expect("fixture store");
    let project = store.add_project(folder, 1).expect("fixture project");
    for (id, mode) in [(WORKER, "auto"), (ASK, "default"), (ERROR, "auto")] {
        let summary: ThreadSummary = serde_json::from_value(json!({
            "id":id, "projectId":project.id, "title":id, "agent":"claude",
            "model":null, "permissionMode":mode, "via":"nexus", "status":"idle", "costUsd":0.,
            "nexusSessions":[], "createdAt":1, "updatedAt":1, "archived":false
        }))
        .expect("fixture summary");
        store
            .insert_thread(&ThreadRecord {
                summary,
                native_id: "unused".into(),
                native_started: false,
                scope: "fixture".into(),
                fork_from: None,
                seed: None,
                automatic_title: false,
                delivered_seq: 0,
                halt: None,
            })
            .expect("fixture session");
    }
    Workbench::new(
        store,
        Arc::new(NoAgent),
        Config {
            scope: "fixture".into(),
            shell: nexus_workbench::process::Shell::Login,
            terminal: true,
            ..Config::default()
        },
    )
    .expect("fixture workbench")
}

fn fixture_wrap(launch: &Spawn, agent: SessionAgent, thread: Option<&str>, purpose: Use) -> io::Result<Option<Spawn>> {
    assert_eq!(agent, SessionAgent::Claude);
    assert!(matches!(purpose, Use::Terminal));
    let thread = thread.expect("terminal has a session id");
    if thread == ERROR {
        return Err(io::Error::other("Fixture sandbox declined launch."));
    }
    let closed = launch.cwd.join("private");
    let plan = Plan {
        open: vec![closed.join(thread)],
        closed: vec![closed],
        ..Plan::default()
    };
    #[cfg(target_os = "linux")]
    return sandboxed_terminal(launch.clone(), &plan, tool()?).map(Some);
    #[cfg(not(target_os = "linux"))]
    Ok(Some(sandboxed_with(launch.clone(), &plan, tool()?)))
}

/// Read through the exit or a line the fixture prints. The line is checked before the command echo can be mistaken
/// for output.
async fn read_until(wb: &Workbench, thread: &str, id: &Value, line: Option<&str>) -> (Value, String) {
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        let mut after = 0;
        let mut output = String::new();
        loop {
            let receipt = wb
                .terminal(
                    thread,
                    "read",
                    json!({
                        "id":id,"after":after,"wait_ms":250
                    }),
                    false,
                )
                .await
                .expect("read the terminal");
            output.push_str(receipt["output"].as_str().unwrap_or_default());
            if receipt["terminal"]["exitCode"].is_number()
                || line.is_some_and(|line| output.lines().any(|printed| printed == line))
            {
                return (receipt["terminal"].clone(), output);
            }
            after = receipt["next"].as_u64().expect("output cursor");
        }
    })
    .await
    .expect("terminal produced a line or exited")
}

#[tokio::test]
async fn shared_terminal_uses_the_sandbox_and_retains_pty_control() {
    const SUBPROCESS: &str = "NEXUS_TEST_TERMINAL_SANDBOX_CHILD";
    if std::env::var_os(SUBPROCESS).is_none() {
        // Workbench's hooks are process-wide.
        let output = nexus_workbench::process::command(std::env::current_exe().expect("test executable"))
            .args([
                "shared_terminal_uses_the_sandbox_and_retains_pty_control",
                "--nocapture",
            ])
            .env(SUBPROCESS, "1")
            .env("SHELL", "/bin/sh")
            .output()
            .expect("isolated sandbox fixture");
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    #[cfg(target_os = "linux")]
    if trusted_executables(BWRAP_PATHS.map(Path::new)).next().is_none() {
        eprintln!("Sandbox test skipped. No bubblewrap at a trusted system path.");
        return;
    }
    tool().expect("real sandbox launcher");
    nexus_workbench::agent_sandbox::install(fixture_wrap, |_, _| Policy::Desktop);

    let folder = tempfile::tempdir().expect("fixture folder");
    std::fs::create_dir_all(folder.path().join("private").join(WORKER)).expect("session folder");
    std::fs::write(folder.path().join("private/closed"), "closed").expect("closed fixture");
    std::fs::write(folder.path().join("private").join(WORKER).join("open"), "open").expect("open fixture");
    let wb = workbench(folder.path());

    let command = format!("test ! -r private/closed && test -r private/{WORKER}/open && test -t 0 && exit 7");
    let run = wb
        .terminal(
            WORKER,
            "run",
            json!({"command": command, "request_id":"run","wait_ms":5000}),
            false,
        )
        .await
        .expect("sandboxed run");
    assert_eq!(run["exitCode"], 7, "{run}");

    let shell = wb
        .terminal(WORKER, "open", json!({"request_id":"open"}), false)
        .await
        .expect("sandboxed shell");
    let id = &shell["id"];
    wb.terminal(WORKER, "resize", json!({"id":id,"rows":41,"cols":91}), true)
        .await
        .expect("resize");
    let data = format!(
        "if test ! -r private/closed && test -r private/{WORKER}/open && test -t 0; then echo SHELL_CHECKED; fi; stty size\n"
    );
    wb.terminal(
        WORKER,
        "input",
        json!({"id":id,"lease":shell["lease"],"data":data}),
        false,
    )
    .await
    .expect("shell input");
    let (running, output) = read_until(&wb, WORKER, id, Some("41 91")).await;
    assert_eq!(running["status"], "running");
    assert!(output.lines().any(|line| line.ends_with("SHELL_CHECKED")), "{output}");

    wb.terminal(
        WORKER,
        "input",
        json!({"id":id,"lease":shell["lease"],"data":"exit 4\n"}),
        false,
    )
    .await
    .expect("exit shell");
    let (ended, _) = read_until(&wb, WORKER, id, None).await;
    assert_eq!(ended["exitCode"], 4, "{ended}");

    let interruptible = wb
        .terminal(
            WORKER,
            "run",
            json!({
                "command":"trap 'exit 42' INT; echo READY; sleep 60 & wait",
                "request_id":"interruptible","wait_ms":0,
            }),
            false,
        )
        .await
        .expect("foreground command");
    let id = &interruptible["id"];
    let (running, _) = read_until(&wb, WORKER, id, Some("READY")).await;
    assert_eq!(running["status"], "running");
    wb.terminal(
        WORKER,
        "interrupt",
        json!({"id":id,"lease":interruptible["lease"]}),
        false,
    )
    .await
    .expect("Ctrl+C");
    let (ended, _) = read_until(&wb, WORKER, id, None).await;
    assert_eq!(ended["exitCode"], 42, "{ended}");

    // The thread that requested this process exits before the command is read or stopped.
    let runtime = tokio::runtime::Handle::current();
    let workbench = wb.clone();
    let kept = std::thread::spawn(move || {
        runtime.block_on(workbench.terminal(
            WORKER,
            "run",
            json!({
                "command":"sleep 60 & echo READY; wait", "request_id":"kept", "wait_ms":0, "keep_running":true
            }),
            false,
        ))
    })
    .join()
    .expect("request thread")
    .expect("background command");
    let (running, _) = read_until(&wb, WORKER, &kept["id"], Some("READY")).await;
    assert_eq!(running["status"], "running");
    assert_eq!(running["waits"], false);
    wb.terminal(WORKER, "stop", json!({"id":kept["id"]}), false)
        .await
        .expect("stop background command");
    let (stopped, _) = read_until(&wb, WORKER, &kept["id"], None).await;
    assert_eq!(stopped["status"], "interrupted");

    let marker = folder.path().join("started");
    let error = wb
        .terminal(
            ERROR,
            "run",
            json!({
                "command":"touch started","request_id":"error","wait_ms":5000
            }),
            false,
        )
        .await
        .expect_err("hook error");
    assert!(error.contains("Fixture sandbox declined launch."), "{error}");
    assert!(!marker.exists());

    for (request, edited, exit) in [("unchanged", false, 8), ("edited", true, 9)] {
        let staged = wb
            .terminal(
                ASK,
                "run",
                json!({
                    "command":"test ! -r private/closed && exit 8", "request_id":request
                }),
                false,
            )
            .await
            .expect("staged");
        let args = if edited {
            json!({"id":staged["id"], "expected_command":staged["command"],"command":"test -r private/closed && exit 9"})
        } else {
            json!({"id":staged["id"], "expected_command":staged["command"]})
        };
        wb.terminal(ASK, "execute", args, true).await.expect("approved");
        let (ended, _) = read_until(&wb, ASK, &staged["id"], None).await;
        assert_eq!(ended["exitCode"], exit, "{ended}");
    }

    let shell = wb
        .terminal(WORKER, "open", json!({"request_id":"person"}), true)
        .await
        .expect("person's shell");
    let returned = wb
        .terminal(WORKER, "return", json!({"id":shell["id"]}), true)
        .await
        .expect("return control");
    let error = wb
        .terminal(
            WORKER,
            "input",
            json!({
                "id":shell["id"], "lease":returned["lease"], "data":"echo hello\n"
            }),
            false,
        )
        .await
        .expect_err("person's shell is outside the sandbox");
    assert!(error.contains("Use terminal_open"), "{error}");
    wb.terminal(WORKER, "stop", json!({"id":shell["id"]}), true)
        .await
        .expect("stop person's shell");
    let _ = read_until(&wb, WORKER, &shell["id"], None).await;
}
