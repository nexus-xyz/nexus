//! The organization says that this computer keeps nothing, and sessions from before are on disk.

use super::*;
use nexus_host::keeps_nothing::REFUSAL;

/// In the folder of what the app saved: the policy is off while this file is there.
const KEEP_NOTHING: &str = "keep-nothing";

/// The policy, as the service's process reads it.
pub fn allows_local_cache() -> bool {
    !std::env::var_os(SAVED_IN).is_some_and(|folder| Path::new(&folder).join(KEEP_NOTHING).exists())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_session_starts_and_the_saved_ones_can_be_read_and_deleted() {
    let root = common::root("closed-nothing");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600));
    let _ends = Ends(local.clone(), root.clone());
    // A fork and a subsession need a commit to start from.
    let commit = "git init --quiet && git -c user.name=a -c user.email=a@example.com commit --quiet --allow-empty -m a";
    let made = nexus_workbench::process::async_command("/bin/sh")
        .args(["-c", commit])
        .current_dir(root.join("repo"))
        .status()
        .await;
    assert!(made.expect("a repository").success());
    local.start().await.expect("the service starts");

    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    // A subsession starts only in a trusted project.
    let trust = json!({ "projectId": project["id"], "trusted": true });
    cli.call("wb_project_claude_trust_set", trust).await.expect("trusted");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "write a file", "images": [], "worktree": null,
    });
    let old = cli.call("wb_thread_create", start.clone()).await.expect("a session")["id"].clone();
    let events = async || {
        let args = json!({ "threadId": old, "afterSeq": 0 });
        let events = cli.call("wb_thread_events", args).await.expect("its log");
        events.as_array().cloned().unwrap_or_default()
    };
    eventually("the turn's end", Duration::from_secs(20), async || {
        let events = events().await;
        events
            .iter()
            .any(|event| event["event"]["kind"] == "turnEnd")
            .then_some(())
    })
    .await;
    let saved = async || {
        let sessions = cli.call("wb_threads", json!({})).await.expect("the sessions");
        let sessions = sessions.as_array().expect("sessions").clone();
        sessions
            .into_iter()
            .map(|session| session["id"].clone())
            .collect::<Vec<_>>()
    };

    std::fs::write(root.join("saved").join(KEEP_NOTHING), "").expect("the policy");
    let starts = [
        ("wb_thread_create", start),
        ("wb_thread_fork", json!({ "threadId": old })),
        (
            "wb_subsession_start",
            json!({ "threadId": old, "text": "write a file" }),
        ),
        ("wb_side_chat", json!({ "threadId": old })),
    ];
    let mut started = Vec::new();
    for (call, args) in starts {
        match cli.call(call, args).await {
            Err(error) if error.to_string() == REFUSAL => {}
            other => started.push(format!("{call}: {other:?}")),
        }
    }
    // Another app, on version 2.
    let start = json!({
        "project": project["id"], "text": "write a file", "agent": "claude", "worktree": false,
        "idempotencyKey": "start-1",
    });
    let answer = call_v2(&local, "createSession", start).await;
    if answer["error"]["message"] != REFUSAL {
        started.push(format!("createSession: {answer}"));
    }
    assert!(started.is_empty(), "not refused:\n{}", started.join("\n"));

    assert_eq!(saved().await, std::slice::from_ref(&old));
    assert!(!events().await.is_empty());
    let delete = json!({ "session": old, "idempotencyKey": "delete-1" });
    let deleted = call_v2(&local, "deleteSession", delete).await;
    assert!(deleted["ok"].is_object(), "{deleted}");
    assert_eq!(saved().await, Vec::<Value>::new());
    cli.close();
}
