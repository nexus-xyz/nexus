//! The `fullWorkspace` feature on real repositories: what the shared scenarios cannot set up.

use nexus_protocol::conformance::SetupWorkspace;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::played_folder::{git, make, write};
use super::watch_tests::{call, host};

fn setup(value: Value) -> SetupWorkspace {
    serde_json::from_value(value).expect("a setup")
}

async fn read(host: &mut Host, name: &str, mut args: Value) -> Value {
    args["session"] = "a".into();
    let mut answer = call(host, name, args).await;
    assert!(answer["ok"].is_object(), "{answer}");
    answer["ok"].take()
}

fn paths(entries: &Value) -> Vec<String> {
    let entries = entries.as_array().expect("a list").iter();
    let path = |entry: &Value| entry["path"].as_str().map(str::to_owned);
    entries.map(|entry| path(entry).expect("a path")).collect()
}

#[test]
fn a_whole_patch_says_the_same_as_each_files_diff() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let long = "one\ntwo\nthree\nfour\n";
        make(
            &folder,
            &setup(json!({"files": {
                "a.txt": {"text": "diff --git a/b.txt b/b.txt\n", "was": "old\n"},
                "b.txt": {"text": "new\n", "was": "old\n"},
                "gone.txt": {"was": "bye\n"},
                "old name.txt": {"text": long},
                "é b/ü.txt": {"text": "new\n", "was": "old\n"},
                "empty": {"text": "", "git": "untracked"},
            }})),
        );
        std::fs::rename(folder.join("old name.txt"), folder.join("moved.txt")).expect("renamed");
        write(&folder, "moved.txt", format!("{long}five\n"));
        // Git puts this name in quotes. Windows takes no such name.
        let quoted = !cfg!(windows);
        if quoted {
            write(&folder, "tab\there.txt", "new\n");
        }

        let against = json!({"kind": "head"});
        let patch = read(&mut host, "listSessionDiffs", json!({"against": against})).await;
        assert!(patch["next"].is_null());
        let diffs = patch["diffs"].as_array().expect("diffs");
        assert_eq!(diffs.len(), 6 + usize::from(quoted), "{patch}");
        for diff in diffs {
            let args = json!({"path": diff["file"]["path"], "against": against});
            let alone = read(&mut host, "getSessionDiff", args).await;
            assert_eq!((&diff["file"], &diff["hunks"]), (&alone["file"], &alone["hunks"]));
        }
        let moved = diffs.iter().find(|diff| diff["file"]["path"] == "moved.txt");
        assert_eq!(moved.expect("the moved file")["file"]["from"], "old name.txt");
    });
}

#[test]
fn what_a_session_changed_is_from_its_first_checkpoint_to_its_last() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(
            &folder,
            &setup(json!({"files": {"before.txt": {"text": "a\n", "git": "untracked"}}})),
        );
        let against = json!({"against": {"kind": "session"}});
        let none = read(&mut host, "getSessionChanges", against.clone()).await;
        assert_eq!(none["files"], json!([]), "with no checkpoint nobody knows");

        let checkpoint = |seq: i64| {
            let name = nexus_workbench::changes_source::checkpoint_prefix("a");
            nexus_workbench::git::checkpoint(&folder, &format!("{name}{seq:010}")).expect("a checkpoint");
        };
        checkpoint(0);
        write(&folder, "one.txt", "1\n");
        checkpoint(3);
        write(&folder, "two.txt", "2\n");
        // A turn runs, so its changes count already.
        let running = read(&mut host, "getSessionChanges", against.clone()).await;
        assert_eq!(paths(&running["files"]), ["one.txt", "two.txt"]);

        let end = json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null,
            "durationMs": 1, "error": null});
        host.sessions["a"]
            .does(serde_json::from_value(end).expect("an event"))
            .expect("stored");
        host.sessions["a"].rests().expect("stored");
        let ended = read(&mut host, "getSessionChanges", against).await;
        assert_eq!(
            paths(&ended["files"]),
            ["one.txt"],
            "what the person did since is theirs"
        );
        let git = read(&mut host, "getSessionGit", json!({})).await;
        assert_eq!(git["recordedTurns"], json!([3]), "the first checkpoint is of no turn");
    });
}

#[test]
fn a_list_of_every_file_stays_out_of_ignored_folders_and_other_repositories() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(
            &folder,
            &setup(json!({"files": {
                ".gitignore": {"text": "node_modules\n*.log\n"},
                "gone.txt": {"was": "bye\n"},
                "src/a.rs": {"text": "a\n"},
            }})),
        );
        for path in [
            "node_modules/x/index.js",
            "node_modules/y.js",
            "src/b.log",
            "src/new.rs",
        ] {
            write(&folder, path, "x\n");
        }
        make(
            &folder.join("vendor/lib"),
            &setup(json!({"files": {"c.c": {"text": "c\n"}}})),
        );

        let all = read(&mut host, "listSessionFiles", json!({"recursive": true})).await;
        assert_eq!(
            paths(&all["entries"]),
            [
                ".gitignore",
                "node_modules",
                "src/a.rs",
                "src/b.log",
                "src/new.rs",
                "vendor/lib"
            ],
        );
        assert_eq!(all["entries"][1]["ignored"], true);
        assert_eq!(
            (&all["entries"][5]["kind"], &all["entries"][5]["ignored"]),
            (&json!("folder"), &Value::Null)
        );
        let inside = read(
            &mut host,
            "listSessionFiles",
            json!({"recursive": true, "path": "node_modules"}),
        )
        .await;
        assert_eq!(
            paths(&inside["entries"]),
            ["node_modules/x/index.js", "node_modules/y.js"]
        );
    });
}

#[test]
fn the_pages_of_one_list_read_the_folder_once() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(
            &folder,
            &setup(json!({"files": {"a.rs": {"text": "a\n"}, "c.rs": {"text": "c\n"}}})),
        );
        let page = |cursor: Value| json!({"recursive": true, "limit": 1, "cursor": cursor});

        let first = read(&mut host, "listSessionFiles", page(Value::Null)).await;
        assert_eq!(paths(&first["entries"]), ["a.rs"]);
        assert_eq!(first["next"], "a.rs");
        write(&folder, "b.rs", "b\n");
        let second = read(&mut host, "listSessionFiles", page(json!("a.rs"))).await;
        assert_eq!(paths(&second["entries"]), ["c.rs"]);
        assert_eq!(second["next"], Value::Null);

        let again = read(&mut host, "listSessionFiles", json!({"recursive": true})).await;
        assert_eq!(paths(&again["entries"]), ["a.rs", "b.rs", "c.rs"]);
        let anew = read(&mut host, "listSessionFiles", page(json!("a.rs"))).await;
        assert_eq!(paths(&anew["entries"]), ["b.rs"], "no page before it is kept");
    });
}

#[test]
fn a_rename_in_an_inner_repository_has_both_paths_from_the_folder() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let files = json!({"api/old.txt": {"text": "one\ntwo\n"}, "api/b.txt": {"text": "b\n"}});
        make(
            &folder,
            &setup(json!({"repository": false, "repositories": ["api"], "files": files})),
        );
        std::fs::rename(folder.join("api/old.txt"), folder.join("api/new.txt")).expect("renamed");
        let ask = json!({"against": {"kind": "head"}, "repo": "api"});
        for name in ["getSessionChanges", "listSessionDiffs"] {
            let answer = read(&mut host, name, ask.clone()).await;
            let file = match name {
                "getSessionChanges" => &answer["files"][0],
                _ => &answer["diffs"][0]["file"],
            };
            assert_eq!(
                (&file["path"], &file["from"]),
                (&json!("api/new.txt"), &json!("api/old.txt"))
            );
        }
        // It is outside this repository, so it did not change in it.
        write(&folder, "notes.txt", "n\n");
        let mut args = ask.clone();
        args["path"] = "notes.txt".into();
        let other = read(&mut host, "getSessionDiff", args).await;
        assert_eq!(other["file"], Value::Null);
        let first = read(
            &mut host,
            "listSessionDiffs",
            json!({"against": ask["against"], "repo": "api"}),
        )
        .await;
        let after = json!({"against": ask["against"], "repo": "api", "cursor": first["diffs"][0]["file"]["path"]});
        assert_eq!(read(&mut host, "listSessionDiffs", after).await["diffs"], json!([]));
    });
}

#[test]
fn a_rebase_that_conflicts_names_the_files_and_changes_nothing() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(&folder, &setup(json!({"files": {"a.txt": {"text": "start\n"}}})));
        let remote = folder.with_file_name("remote.git");
        let other = folder.with_file_name("other");
        let of = |path: &std::path::Path| path.to_string_lossy().into_owned();
        git(&folder, &["clone", "--quiet", "--bare", ".", &of(&remote)]);
        git(&folder, &["remote", "add", "origin", &of(&remote)]);

        let push = |key: &str| json!({"session": "a", "action": {"kind": "push"}, "idempotencyKey": key});
        let early = call(&mut host, "runSessionGit", push("k-0")).await;
        assert_eq!(early["error"]["code"], "git_failed", "the agent works: {early}");
        host.sessions["a"].rests().expect("stored");
        // The branch has no upstream before its first push.
        let pushed = read(&mut host, "runSessionGit", push("k-1")).await;
        assert_eq!(
            pushed["upstream"],
            json!({"name": "origin/main", "ahead": 0, "behind": 0})
        );

        git(&folder, &["clone", "--quiet", &of(&remote), &of(&other)]);
        write(&other, "a.txt", "theirs\n");
        let user = ["-c", "user.name=Other", "-c", "user.email=other@example.invalid"];
        let commit = ["-c", "commit.gpgsign=false", "commit", "--quiet", "-am", "Theirs"];
        git(&other, &[&user[..], &commit[..]].concat());
        git(&other, &["push", "--quiet"]);
        write(&folder, "a.txt", "mine\n");
        git(&folder, &["commit", "--quiet", "-am", "Mine"]);

        let pull = json!({"session": "a", "action": {"kind": "pull", "rebase": true}, "idempotencyKey": "k-2"});
        let refused = call(&mut host, "runSessionGit", pull).await;
        assert_eq!(refused["error"]["code"], "git_failed", "{refused}");
        assert_eq!(refused["error"]["nexus"]["conflicts"], json!(["a.txt"]));
        let now = read(&mut host, "getSessionGit", json!({})).await;
        assert_eq!(
            (&now["branch"], &now["commits"][0]["subject"]),
            (&json!("main"), &json!("Mine"))
        );
        assert_eq!(now["uncommitted"]["files"], 0);
        host.settle().await;
    });
}
