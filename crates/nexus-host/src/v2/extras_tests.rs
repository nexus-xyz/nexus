//! The `workspaceExtras` operations on sessions that the shared scenarios cannot set up: one with a branch of its own,
//! one whose agent pushed, and one with a project.

use nexus_workbench::core_test::Facts;
use nexus_workbench::pushed_branches::pushed_in;
use serde_json::{Value, json};

use super::conformance_tests::{Host, SCOPE, on_a_still_clock};
use super::watch_tests::{call, host};

const FIRST: &str = "https://github.com/owner/name/pull/1";
const SECOND: &str = "https://github.com/owner/name/pull/2";

/// Adds an idle session with these fields in its summary.
fn add(host: &mut Host, id: &str, summary: Value) {
    let Value::Object(summary) = summary else {
        panic!("a summary has fields")
    };
    let facts = Facts {
        id: id.into(),
        title: id.into(),
        scope: SCOPE.into(),
        summary,
        folder: host.folder().to_path_buf(),
        ..Facts::default()
    };
    let played = host.server.api.workbench().play_session(&facts, &[]);
    host.sessions.insert(id.into(), played.expect("a session"));
}

fn worktree(more: Value) -> Value {
    let mut worktree = json!({"path": "/w", "branch": "feat", "base": "origin/main"});
    for (field, value) in more.as_object().expect("fields") {
        worktree[field] = value.clone();
    }
    json!({ "worktree": worktree })
}

async fn change(host: &mut Host, session: &str, key: &str, change: Value) -> Value {
    let args = json!({"session": session, "change": change, "idempotencyKey": key});
    call(host, "changeSessionPullRequests", args).await
}

async fn row(host: &mut Host, session: &str) -> Value {
    call(host, "getSession", json!({ "session": session })).await["ok"]["row"].take()
}

#[test]
fn a_found_pull_request_links_to_the_branch_and_wakes_a_settled_session() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let mut summary = worktree(json!({}));
        summary["settledAt"] = 5.into();
        add(&mut host, "own", summary);
        assert_eq!(row(&mut host, "own").await["listing"]["settled"], true);

        let found = change(&mut host, "own", "k1", json!({"kind": "found", "url": FIRST})).await;
        assert_eq!(found["ok"]["pullRequests"], json!([{ "url": FIRST }]), "{found}");
        assert_eq!(row(&mut host, "own").await["listing"]["settled"], false);
    });
}

#[test]
fn a_review_keeps_its_one_pull_request() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let review = json!({"url": FIRST, "number": 1});
        add(
            &mut host,
            "review",
            worktree(json!({"pullRequest": FIRST, "review": review})),
        );
        for (key, kind) in [("k1", "attach"), ("k2", "detach")] {
            let refused = change(&mut host, "review", key, json!({"kind": kind, "urls": [SECOND]})).await;
            assert_eq!(refused["error"]["param"], "change", "{refused}");
        }
        let pulls = call(&mut host, "getSessionPullRequests", json!({"session": "review"})).await;
        assert_eq!(pulls["ok"]["pullRequests"], json!([{ "url": FIRST }]));
    });
}

#[test]
fn the_branches_an_agent_pushed_come_with_their_repository_and_time() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let printed = "To https://github.com/owner/name.git\n * [new branch]      feat -> feat\n";
        let pushed = pushed_in(printed);
        assert_eq!(pushed.len(), 1);
        let workbench = host.server.api.workbench();
        workbench.remember_pushed("a", &pushed).expect("stored");
        let mut pulls = call(&mut host, "getSessionPullRequests", json!({"session": "a"})).await;
        let branch = pulls["ok"]["pushedBranches"][0].take();
        assert_eq!(
            (&branch["host"], &branch["repository"], &branch["branch"]),
            (&json!("github.com"), &json!("owner/name"), &json!("feat"))
        );
        let at = branch["at"].as_str().expect("a time");
        assert!(nexus_protocol::conformance::is_rfc3339(at), "{at}");
    });
}

#[test]
fn a_merge_archives_a_free_session_and_leaves_a_busy_one() {
    on_a_still_clock(async {
        // "busy" has a turn under way.
        let mut host = host(&["busy"], json!({})).await;
        add(&mut host, "free", json!({}));
        let merged = json!({"kind": "merged", "number": 7, "archive": true});
        for (key, session, archived) in [("k1", "busy", false), ("k2", "free", true)] {
            let answer = change(&mut host, session, key, merged.clone()).await;
            assert!(answer["ok"].is_object(), "{answer}");
            let row = row(&mut host, session).await;
            assert_eq!(row["listing"]["settled"], archived, "{row}");
            assert_eq!(row["archived"], archived, "{row}");
        }
    });
}

#[test]
fn a_session_names_the_project_whose_commands_it_can_run() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let folder = host.folder().join("website");
        std::fs::create_dir(&folder).expect("a folder");
        let folder = folder.to_string_lossy().into_owned();
        let project = host.server.api.project_add(folder, true).await.expect("a project").id;
        add(&mut host, "in", json!({ "projectId": project }));

        let commands = json!([{"id": "c1", "name": "Dev", "command": "npm run dev"}]);
        let by_session = json!({"session": "in", "commands": commands, "idempotencyKey": "k1"});
        let saved = call(&mut host, "setProjectCommands", by_session).await;
        assert_eq!(saved["ok"]["commands"], commands, "{saved}");
        for args in [json!({"session": "in"}), json!({ "project": project })] {
            let read = call(&mut host, "getProjectCommands", args).await;
            assert_eq!(read["ok"]["commands"], commands, "{read}");
        }
        let gone = call(&mut host, "getProjectCommands", json!({"session": "none"})).await;
        assert_eq!(gone["error"]["code"], "session_not_found");
    });
}

#[test]
fn a_file_larger_than_one_call_takes_is_written_whole() {
    on_a_still_clock(async {
        use base64::Engine as _;
        let mut host = host(&["a"], json!({})).await;
        let most = nexus_protocol::hello::Limits::default().file_bytes.expect("a limit") as usize;
        let content: Vec<u8> = (0..most * 2 + 7).map(|at| (at % 251) as u8).collect();
        let chunks: Vec<&[u8]> = content.chunks(most).collect();
        let mut id = Value::Null;
        for (at, chunk) in chunks.iter().enumerate() {
            let data = base64::engine::general_purpose::STANDARD.encode(chunk);
            let args = json!({"session": "a", "upload": "u", "name": "a.bin", "mediaType": "text/plain", "data": data,
                "done": at + 1 == chunks.len(), "idempotencyKey": format!("u{at}")});
            id = call(&mut host, "uploadAttachment", args).await["ok"]["attachment"].take();
        }
        let args =
            json!({"session": "a", "path": "a.bin", "attachment": id, "baseSha256": null, "idempotencyKey": "k"});
        let written = call(&mut host, "writeSessionUpload", args).await;
        assert_eq!(written["ok"]["size"], content.len(), "{written}");
        let file = std::fs::read(host.folder().join("a.bin")).expect("the file");
        assert!(file == content);
    });
}
