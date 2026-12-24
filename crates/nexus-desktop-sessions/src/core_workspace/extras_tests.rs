//! A large save, pull requests and project commands, with the same answers as from the workbench itself.

use nexus_workbench::output_files;
use nexus_workbench::pushed_branches::{Pushed, pushed_in};

use super::*;

const PULL: &str = "https://github.com/owner/name/pull/7";

async fn with_extras() -> Rig {
    let mut rig = rig().await;
    let features = json!(["sessions", "fullWorkspace", "workspaceExtras"]);
    rig.core = core(&rig.workbench, features).await.expect("the server has it all");
    rig
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_over_the_servers_limit_is_saved_whole() {
    let rig = with_extras().await;
    let read = || std::fs::read_to_string(rig.folder.join("README.md")).expect("the file");
    let save =
        |expected: &str, text: &str| json!({"threadId": "t1", "path": "README.md", "expected": expected, "text": text});
    // The most that the editor saves goes up in two pieces.
    let large = "0123456789abcdef".repeat(output_files::MAX_TEXT as usize / 16);
    assert_eq!(
        rig.ask("wb_file_write", save("# Hello\n", &large)).await,
        Ok(Value::Null)
    );
    assert!(read() == large, "the whole file");

    let other = large.replace('0', "-");
    assert_eq!(
        rig.ask("wb_file_write", save("# Hello\n", &other)).await,
        Err(output_files::CHANGED_ON_DISK.into())
    );
    assert_eq!(rig.ask("wb_file_write", save(&large, &other)).await, Ok(Value::Null));
    assert!(read() == other, "the next save too");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sessions_pull_requests_change_as_on_the_workbench() {
    let rig = with_extras().await;
    let pulls = || {
        let threads = rig.workbench.threads().expect("the sessions");
        let thread = threads.iter().find(|thread| thread.id == "t1").expect("the session");
        thread.pulls().into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let urls = json!({"threadId": "t1", "urls": [PULL]});
    assert_eq!(rig.ask("wb_attach_pull_requests", urls.clone()).await, Ok(Value::Null));
    assert_eq!(pulls(), [PULL]);
    assert_eq!(rig.ask("wb_detach_pull_requests", urls).await, Ok(Value::Null));
    assert!(pulls().is_empty());
    // Not a web address: the engine's words.
    let bad = json!({"threadId": "t1", "urls": ["file:///etc/passwd"]});
    assert!(rig.ask("wb_attach_pull_requests", bad).await.is_err());

    let pushed = pushed_in("To https://github.com/owner/name.git\n * [new branch]      feat -> feat\n");
    rig.workbench.remember_pushed("t1", &pushed).expect("stored");
    let ours = rig.get("wb_pushed_branches", json!({"threadId": "t1"})).await;
    let ours: Vec<Pushed> = serde_json::from_value(ours).expect("branches");
    let theirs = rig.workbench.pushed_branches("t1").expect("branches");
    assert_eq!((ours.len(), Pushed::pairs(ours)), (1, theirs));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_without_the_extras_leaves_them_to_the_older_way() {
    let rig = rig().await;
    for (call, args) in [
        ("wb_pushed_branches", json!({})),
        ("wb_link_pull_request", json!({ "url": PULL })),
        ("wb_settle_merged", json!({ "number": 7 })),
        ("wb_project_scripts", json!({ "projectId": "p1" })),
        ("wb_project_scripts_set", json!({ "projectId": "p1", "scripts": [] })),
    ] {
        assert!(rig.core.call(call, &args).await.is_none(), "{call}");
    }
}
