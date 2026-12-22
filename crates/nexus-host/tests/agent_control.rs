//! The agent control test (docs/protocol, Testing): a client in TypeScript, in its own process and with none of our Rust
//! code, starts a session on the host's real port. Its agent starts two more. The client reads the turn of each one.
//! The stand-in `claude` (nexus-workbench's src/bin/fake-claude.rs, `orchestrate`) plays the agents.

// As orchestra.rs: the stand-in reaches the host's own tools there.
#![cfg(unix)]

use std::process::Stdio;
use std::time::Duration;

use nexus_workbench::api::{Answer, Request};
use nexus_workbench::process;
use nexus_workbench::session_choice::Preference;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::watch;

mod common;

use common::{TOKEN, start_switch};

/// How long the whole run may take on a busy machine.
const COMES: Duration = Duration::from_secs(120);
/// What the stand-in answers to its first message.
const ANSWER: &str = "Message 1 of this session.";

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .status()
        .is_ok_and(|status| status.success());
    assert!(ok, "git {args:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_typescript_client_starts_a_session_that_delegates_two_tasks() {
    let host = start_switch("control");
    git(&host.repo, &["init", "--quiet", "--initial-branch", "main"]);
    git(&host.repo, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    let set = async |call: &str, args: Value| {
        let request = Request {
            id: 1,
            call: call.into(),
            args,
        };
        match host.api.answer(request).await.answer {
            Answer::Ok(value) => value,
            Answer::Error(error) => panic!("{call}: {error}"),
        }
    };
    let project = set("wb_project_add", json!({"path": host.repo})).await["id"].clone();
    // The person trusts the project and turned its sessions' own sessions on.
    set(
        "wb_project_orchestration_set",
        json!({"projectId": project, "on": true}),
    )
    .await;
    set(
        "wb_project_claude_trust_set",
        json!({"projectId": project, "trusted": true}),
    )
    .await;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("ws://{}/", listener.local_addr().expect("its address"));
    let (_running, stop) = watch::channel(false);
    let server = host.server.clone();
    nexus_task::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            nexus_task::spawn(nexus_host::server::connection(stream, server.clone(), stop.clone()));
        }
    });

    // The person lets the lead start each session, on the computer's own card.
    let workbench = host.api.workbench().clone();
    let person = nexus_task::spawn(async move {
        loop {
            for thread in workbench.threads().expect("the sessions") {
                for choice in &thread.start_choices {
                    // The agent can take the card back first.
                    let _ = workbench.answer_session_start(&thread.id, &choice.id, Preference::New, false);
                }
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    });

    let start = json!({
        "project": project, "text": "orchestrate claude 2", "agent": "claude", "provider": "nexus",
        "mode": "acceptEdits", "worktree": false,
    });
    let client = Command::new("node")
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/kit/scripts"))
        .args([
            "--experimental-transform-types",
            "--import",
            "./run-ts.mjs",
            "agent-control.ts",
        ])
        .arg(start.to_string())
        .env("NEXUS_CORE_URL", address)
        .env("NEXUS_CORE_TOKEN", TOKEN)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let ran = tokio::time::timeout(COMES, client).await;
    let ran = ran.expect("the client never ended").expect("Node 22.15 or later");
    person.abort();
    let (said, error) = (
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
    assert!(ran.status.success(), "{error}\n{said}");
    let done: Value = serde_json::from_str(said.lines().last().expect("its last line")).expect("JSON");

    let lead = &done["lead"];
    assert_eq!(lead["turn"]["id"], lead["firstTurn"], "the turn its start named");
    assert_eq!(lead["turn"]["state"], "done");
    assert!(whole(lead).contains(ANSWER), "{lead}");
    let children = done["children"].as_array().expect("its children");
    assert_eq!(children.len(), 2, "{done}");
    for (n, child) in children.iter().enumerate() {
        assert_eq!(child["row"]["parent"], lead["id"]);
        assert_eq!(child["row"]["title"], format!("Builder {}", n + 1));
        assert_eq!(child["turn"]["state"], "done", "{child}");
        assert!(whole(child).contains(ANSWER), "{child}");
        let last = child["seqs"].as_array().expect("its events").len();
        assert_eq!(child["seqs"], json!((1..=last).collect::<Vec<_>>()), "each event once");
    }

    let _ = host.stop.send(true);
    host.api.workbench().shutdown().await;
    let _ = std::fs::remove_dir_all(&host.root);
}

/// The whole text of a session's turn, which is also the last answer its events hold.
fn whole(session: &Value) -> &str {
    let text = session["turn"]["result"]["text"].as_str().expect("a result");
    assert_eq!(session["text"], text);
    text
}
