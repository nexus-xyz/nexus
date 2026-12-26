use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide};
use nexus_workbench::event::ThreadSummary;
use nexus_workbench::{output_files, shell_pty};
use serde_json::json;

use super::super::core_log::tests::{connect, live, opened, watched_with};
use super::super::tests::until;
use super::*;

async fn next(side: &mut ServerSide) -> Value {
    serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON")
}

fn answer(side: &ServerSide, call: &Value, mut answer: Value) {
    answer["id"] = call["id"].clone();
    side.send(Incoming::Text(answer.to_string()));
}

/// Session `t1` as it comes from a server with these features.
async fn followed(machines: &Machines, machine: &str, connections: &mut MemoryServer, features: &[&str]) -> ServerSide {
    machines.transcript(machine, "t1", false);
    let side = watched_with(connections, 2, features).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server(machine, read) == Some(true)).await;
    side
}

fn not_here() -> Result<Value, String> {
    Err(super::super::NOT_HERE.to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_shows_its_files_and_git_without_its_machine() {
    let machines = opened("tabs1");
    assert!(!machines.has_feature("tabs1", output_files::FEATURE));
    let (_client, mut connections) = connect(&machines);
    let features = ["sessions", "fullWorkspace"];
    let mut side = followed(&machines, "tabs1", &mut connections, &features).await;
    assert!(machines.has_feature("tabs1", output_files::FEATURE));
    assert!(
        !machines.has_feature("tabs1", shell_pty::FEATURE),
        "only what these views need"
    );
    assert!(
        !machines.has_feature("tabs1", nexus_workbench::commit_files::FEATURE),
        "this server would commit every change"
    );

    let state = machines.call("tabs1", "wb_git_state", json!({"threadId": "t1", "repo": null}));
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]),
        (&json!("getSessionGit"), &json!({"session": "cs_1"}))
    );
    answer(
        &side,
        &call,
        json!({"ok": {"repository": true, "branch": "main", "folder": "/work/app"}}),
    );
    let state = state.await.expect("an answer").expect("a state");
    assert_eq!(
        (&state["path"], &state["branch"]),
        (&json!("/work/app"), &json!("main"))
    );

    // Git's own words reach the person.
    let args = json!({"threadId": "t1", "repo": null, "message": "", "push": true});
    let push = machines.call("tabs1", "wb_commit", args);
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["action"]),
        (&json!("runSessionGit"), &json!({"kind": "push"}))
    );
    let error = json!({"type": "invalid_request_error", "code": "git_failed", "message": "Git did not do this.",
        "nexus": {"output": "! [rejected] main"}});
    answer(&side, &call, json!({ "error": error }));
    assert_eq!(push.await.expect("an answer"), Err("! [rejected] main".to_owned()));

    // Another session of the machine goes to the machine.
    let other = machines.call("tabs1", "wb_git_state", json!({"threadId": "t2"}));
    assert_eq!(other.await.expect("an answer"), not_here());
}

fn session() -> ThreadSummary {
    let session = json!({
        "id": "t1", "projectId": "p1", "title": "T", "name": "t", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    });
    serde_json::from_value(session).expect("a session")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_a_file_reads_no_git_state_when_the_folder_is_known() {
    let machines = opened("tabs5");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "tabs5", &mut connections, &["sessions", "fullWorkspace"]).await;
    let project = json!({"id": "p1", "name": "app", "path": "/srv/app", "branch": "main", "remotes": [], "addedAt": 1});
    let project = serde_json::from_value(project).expect("a project");
    machines.with_server("tabs5", |server| {
        server.threads.insert("t1".into(), session());
        server.projects.push(project);
    });
    let args = json!({"threadId": "t1", "path": "/srv/app/a.txt"});
    let preview = machines.call("tabs5", "wb_file_preview", args);
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["path"]),
        (&json!("readSessionFile"), &json!("a.txt"))
    );
    let file = json!({"path": "a.txt", "size": 3, "sha256": "0".repeat(64), "encoding": "utf8", "content": "hi\n"});
    answer(&side, &call, json!({ "ok": file }));
    let preview = preview.await.expect("an answer").expect("a preview");
    assert_eq!(
        (&preview["path"], &preview["text"]),
        (&json!("/srv/app/a.txt"), &json!("hi\n"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_pull_request_shows_on_its_session() {
    let machines = opened("tabs2");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "tabs2", &mut connections, &["sessions", "fullWorkspace"]).await;
    machines.with_server("tabs2", |server| server.threads.insert("t1".into(), session()));
    let args =
        json!({"threadId": "t1", "title": "Add it", "body": "Why", "footer": {"text": "By us", "ownReposOnly": true}});
    let opened = machines.call("tabs2", "wb_pull_request", args);
    let call = next(&mut side).await;
    assert_eq!(call["call"], "openSessionPullRequest");
    assert_eq!(
        (&call["args"]["title"], &call["args"]["body"], &call["args"]["footer"]),
        (
            &json!("Add it"),
            &json!("Why"),
            &json!({"text": "By us", "ownReposOnly": true})
        )
    );
    let url = "https://example.invalid/a/b/pull/7";
    answer(&side, &call, json!({"ok": {"url": url, "number": 7}}));
    opened.await.expect("an answer").expect("opened");
    let known = machines.thread("tabs2", "t1").expect("the session");
    assert_eq!(known.pull_requests, [url]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_out_of_the_servers_reach_is_asked_and_woken_over_the_relay() {
    let machines = opened("tabs3");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "tabs3", &mut connections, &["sessions", "fullWorkspace"]).await;
    for call in ["wb_files", "wb_git_fetch"] {
        let asked = machines.call("tabs3", call, json!({"threadId": "t1"}));
        let sent = next(&mut side).await;
        let error = json!({"type": "server_error", "code": "host_offline", "message": "Not now."});
        answer(&side, &sent, json!({ "error": error }));
        assert_eq!(asked.await.expect("an answer"), not_here(), "{call}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_server_leaves_these_views_to_the_machine() {
    let machines = opened("tabs4");
    let (_client, mut connections) = connect(&machines);
    let _side = followed(&machines, "tabs4", &mut connections, &["sessions", "workspace"]).await;
    assert!(!machines.has_feature("tabs4", output_files::FEATURE));
    let args = json!({"threadId": "t1"});
    assert!(machines.tabs_over_core("tabs4", "wb_files", &args).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_projects_commands_come_from_the_session_of_its_machine() {
    let machines = opened("tabs6");
    let (_client, mut connections) = connect(&machines);
    let features = ["sessions", "fullWorkspace", "workspaceExtras"];
    let mut side = followed(&machines, "tabs6", &mut connections, &features).await;
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": "t1", "projectId": "p1", "title": "Site", "agent": "claude", "model": null, "permissionMode": "default",
        "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [], "contextTokens": null,
        "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false
    }))
    .expect("a session");
    machines.with_server("tabs6", |server| server.threads.insert("t1".into(), summary));

    let read = machines.call("tabs6", "wb_project_scripts", json!({ "projectId": "p1" }));
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]),
        (&json!("getProjectCommands"), &json!({"session": "cs_1"}))
    );
    let commands = json!([{"id": "c1", "name": "Dev", "command": "npm run dev"}]);
    answer(&side, &call, json!({"ok": {"commands": commands}}));
    assert_eq!(read.await.expect("an answer").expect("the commands")[0]["name"], "Dev");

    // Another project is not the session's.
    let other = json!({ "projectId": "another" });
    assert!(machines.tabs_over_core("tabs6", "wb_project_scripts", &other).is_none());
    assert!(machines.tabs_over_core("tabs6", "wb_projects", &json!({})).is_none());
}
