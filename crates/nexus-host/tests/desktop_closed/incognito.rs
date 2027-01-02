//! An incognito session, started, renamed and deleted through the protocol, leaves none of its text in the service's
//! files: not in the store, not in its log, and not in a kept command answer.

use super::*;

const FIRST: &str = "first-message-7f3c9e2a-incognito-marker";
const TITLE: &str = "renamed-title-b81d40c6-incognito-marker";

/// Each file under `folder` that holds one of `markers`, with the marker.
fn holding(folder: &Path, markers: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            for marker in markers {
                if bytes.windows(marker.len()).any(|window| window == marker.as_bytes()) {
                    found.push(format!("{}: {marker}", path.display()));
                }
            }
        }
    }
    found
}

fn stop(local: &LocalService) {
    let Some(pid) = local.running() else { return };
    let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGTERM);
    for _ in 0..200 {
        if local.running().is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the service did not stop");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deleted_incognito_session_leaves_no_title_or_message_in_the_service_files() {
    let root = common::root("closed-incognito");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600));
    let _ends = Ends(local.clone(), root.clone());
    local.start().await.expect("the service starts");
    let cli = plain_client(&local).await;
    let project = cli
        .call("wb_project_add", json!({ "path": root.join("repo") }))
        .await
        .expect("project");

    let start = json!({
        "project": project["id"], "text": FIRST, "agent": "claude", "worktree": false, "incognito": true,
        "idempotencyKey": "start-1",
    });
    let started = call_v2(&local, "createSession", start).await;
    let session = started["ok"]["row"]["id"].clone();
    assert!(session.is_string(), "{started}");
    eventually("the turn's end", Duration::from_secs(20), async || {
        let args = json!({ "threadId": session, "afterSeq": 0 });
        let events = cli.call("wb_thread_events", args).await.expect("its log");
        let events = events.as_array().cloned().unwrap_or_default();
        events
            .iter()
            .any(|event| event["event"]["kind"] == "turnEnd")
            .then_some(())
    })
    .await;
    let rename = json!({ "session": session, "title": TITLE, "idempotencyKey": "rename-1" });
    let renamed = call_v2(&local, "updateSession", rename).await;
    assert_eq!(renamed["ok"]["row"]["title"], TITLE, "{renamed}");
    let delete = json!({ "session": session, "idempotencyKey": "delete-1" });
    let deleted = call_v2(&local, "deleteSession", delete).await;
    assert!(deleted["ok"].is_object(), "{deleted}");
    cli.close();

    // A reader can keep the log from emptying at the delete: the next start empties it then.
    stop(&local);
    local.start().await.expect("the service starts again");
    assert_eq!(holding(&local.data, &[FIRST, TITLE]), Vec::<String>::new());
}
