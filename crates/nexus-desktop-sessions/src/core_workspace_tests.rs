//! The views get the same answers over the protocol as from the workbench itself, on real folders. The server's side
//! here is the engine's own code behind a connection in memory, with small pages.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::StreamExt as _;
use futures::future::BoxFuture;
use nexus_protocol::error::ErrorObject;
use nexus_protocol_client::transport::{Incoming, ServerSide, pair_that_answers_pings};
use nexus_protocol_client::{Client, Config, TokioRuntime};
use nexus_workbench::core_test::{Facts, PlayedSession};
use nexus_workbench::diff_comment::parse_lines;
use nexus_workbench::draft::{Context, Kind};
use nexus_workbench::event::Usage;
use nexus_workbench::store::Store;
use nexus_workbench::workspace::Problem;
use nexus_workbench::{DiffSource, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[path = "core_workspace/extras_tests.rs"]
mod extras;

use super::*;
use crate::code_media::server::status_of_diff;

struct NoAgents;

impl Host for NoAgents {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        Box::pin(async { Err("these tests start no agent".into()) })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

const LIMIT: u32 = 64 * 1024;

async fn done<A, T, F>(args: Value, work: impl FnOnce(A) -> F) -> Value
where
    A: DeserializeOwned,
    T: serde::Serialize,
    F: Future<Output = Result<T, Problem>>,
{
    match work(serde_json::from_value(args).expect("the operation's arguments")).await {
        Ok(answer) => json!({ "ok": answer }),
        Err(problem) => {
            let mut error = ErrorObject::new(problem.code, problem.message);
            if let Some(param) = problem.param {
                error = error.with_param(param);
            }
            let details = problem.details.into_iter();
            json!({ "error": details.fold(error, |error, (name, value)| error.with_detail(name, value)) })
        }
    }
}

/// The log of the session: one turn, which ended at event 3.
fn log() -> Value {
    json!([
        {"kind": "turnStart", "turnId": "tu_1"},
        {"kind": "text", "id": "m1", "text": "Done"},
        {"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null, "durationMs": 1, "error": null},
    ])
}

fn events(args: &Value) -> Value {
    let (after, limit) = (
        args["after"].as_u64().expect("after"),
        args["limit"].as_u64().unwrap_or(100),
    );
    let log = log();
    let stored = (1..).zip(log.as_array().expect("events"));
    let page = stored.filter(|(seq, _)| *seq > after && *seq <= after + limit);
    let page = page.map(|(seq, event)| json!({"seq": seq, "at": "2026-12-23T00:00:00Z", "event": event}));
    json!({ "ok": { "events": page.collect::<Vec<_>>(), "head": 3 } })
}

/// What came with `uploadAttachment` and is not written yet.
type Upload = Vec<u8>;

/// The answer of the engine's own code.
async fn engine(workbench: &Workbench, call: &str, args: Value, upload: &mut Upload) -> Value {
    let wb = workbench;
    match call {
        // The engine keeps uploads in the app's folder, which these tests have none of (`nexus_host`'s have).
        "uploadAttachment" => {
            let piece = STANDARD.decode(args["data"].as_str().expect("data")).expect("base64");
            assert!(piece.len() <= 512 * 1024, "the most in one piece");
            upload.extend(piece);
            json!({ "ok": { "attachment": args["done"].as_bool().expect("done").then_some("up_1") } })
        }
        "writeSessionUpload" => {
            assert_eq!(args["attachment"], "up_1");
            let mut args = args;
            args["encoding"] = "utf8".into();
            args["content"] = String::from_utf8(std::mem::take(upload)).expect("text").into();
            done(args, |args| wb.write_session_file(args, u32::MAX)).await
        }
        "getSessionPullRequests" => done(args, |_: Value| wb.session_pull_requests("t1".into())).await,
        "changeSessionPullRequests" => {
            let change = serde_json::from_value(args["change"].clone()).expect("a change");
            done(args, |_: Value| wb.change_session_pull_requests("t1".into(), change)).await
        }
        "getProjectCommands" => done(args, |args| wb.project_commands(args)).await,
        "setProjectCommands" => done(args, |args| wb.set_project_commands(args)).await,
        "listSessionFiles" => done(args, |args| wb.list_session_files(args, 2)).await,
        "searchSessionFiles" => done(args, |args| wb.search_session_files(args, 2)).await,
        "readSessionFile" => done(args, |args| wb.read_session_file(args, LIMIT)).await,
        "readSessionOutput" => done(args, |args| wb.read_session_output(args, LIMIT)).await,
        "writeSessionFile" => done(args, |args| wb.write_session_file(args, LIMIT)).await,
        "listSessionDiffs" => done(args, |args| wb.session_diffs(args, 2, LIMIT)).await,
        "getSessionChanges" => done(args, |args| wb.session_changes(args, 2)).await,
        "getSessionGit" => {
            let repo = args["repo"].as_str().map(str::to_owned);
            done(args, |_: Value| wb.session_git("t1", repo.as_deref())).await
        }
        "runSessionGit" => {
            let (repo, action) = (args["repo"].as_str().map(str::to_owned), args["action"].clone());
            let action = serde_json::from_value(action).expect("an action");
            done(args, |_: Value| wb.run_session_git("t1", repo.as_deref(), action)).await
        }
        "listSessionEvents" => events(&args),
        _ => json!({ "error": ErrorObject::new("unknown_call", "No such call.") }),
    }
}

async fn answers(mut side: ServerSide, workbench: Workbench, features: Value) {
    side.receive().await.expect("the client's hello");
    let hello = json!({"hello": {
        "protocol": 2, "server": {"kind": "gateway", "version": "1", "connection": "co_1"},
        "features": features, "auth": null, "now": "2026-12-23T00:00:00Z",
        "limits": {
            "frameBytes": 1 << 20, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1,
            "reconnectMaxMs": 1, "fileBytes": LIMIT,
        },
    }});
    side.send(Incoming::Text(hello.to_string()));
    let mut upload = Upload::new();
    while let Some(frame) = side.receive().await {
        let call: Value = serde_json::from_str(&frame).expect("JSON");
        assert_eq!(call["args"]["session"], "cs_1");
        let mut args = call["args"].clone();
        args["session"] = "t1".into();
        let mut answer = engine(&workbench, call["call"].as_str().expect("a call"), args, &mut upload).await;
        answer["id"] = call["id"].clone();
        side.send(Incoming::Text(answer.to_string()));
    }
}

struct Rig {
    workbench: Workbench,
    _session: PlayedSession,
    core: CoreWorkspace,
    folder: PathBuf,
    _root: tempfile::TempDir,
}

/// `path` as a person writes it. Windows adds a prefix to a path it looked up, and git takes none of those.
fn plain(path: impl AsRef<Path>) -> String {
    let path = path.as_ref().to_string_lossy();
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
}

/// A folder with files in each state that git knows, with a link out of it.
async fn rig() -> Rig {
    let root = tempfile::tempdir().expect("a folder");
    let folder = root.path().join("project");
    std::fs::create_dir_all(&folder).expect("a folder");
    let folder = PathBuf::from(plain(folder.canonicalize().expect("the folder")));
    git(&folder, &["init", "--quiet", "--initial-branch=main"]);
    for (name, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        // The workbench gives a file with a quoted name the letter of the file before it. The protocol does not.
        ("core.quotePath", "false"),
    ] {
        git(&folder, &["config", name, value]);
    }
    let ten: String = (1..=30).map(|n| format!("fn line_{n}() {{}}\n")).collect();
    for (path, text) in [
        (".gitignore", "target\n*.log\n"),
        ("src/main.rs", ten.as_str()),
        ("src/gone.rs", "bye\n"),
        ("src/old name.rs", "one\ntwo\nthree\nfour\n"),
        ("README.md", "# Hello\n"),
    ] {
        write(&folder, path, text);
    }
    write(&folder, "logo.png", [1, 2, 0, 255]);
    git(&folder, &["add", "--all"]);
    git(&folder, &["commit", "--quiet", "-m", "Start here"]);

    write(&folder, "src/main.rs", ten.replace("line_20()", "changed()") + "last\n");
    std::fs::remove_file(folder.join("src/gone.rs")).expect("removed");
    std::fs::rename(folder.join("src/old name.rs"), folder.join("src/moved.rs")).expect("renamed");
    write(&folder, "src/né w.txt", "caffè 🙂 Needle here\nneedle\n");
    write(&folder, "logo.png", [1, 2, 0, 254]);
    write(&folder, "target/out.txt", "needle\n");
    write(&folder, "run.log", "needle\n");
    write(&folder, "empty", "");
    write(root.path(), "elsewhere.txt", "outside\n");

    let workbench = Workbench::new(
        Store::in_memory().expect("a store"),
        Arc::new(NoAgents),
        nexus_workbench::Config::default(),
    );
    let workbench = workbench.expect("a workbench");
    let facts = Facts {
        id: "t1".into(),
        folder: folder.clone(),
        ..Facts::default()
    };
    let events: Vec<_> = serde_json::from_value(log()).expect("events");
    let session = workbench.play_session(&facts, &events).expect("a session");

    let core = core(&workbench, json!(["sessions", "fullWorkspace"]))
        .await
        .expect("the server has it all");
    Rig {
        workbench,
        _session: session,
        core,
        folder,
        _root: root,
    }
}

async fn core(workbench: &Workbench, features: Value) -> Option<CoreWorkspace> {
    let (transport, mut connections) = pair_that_answers_pings();
    let config = Config::new("test", "1", "t".to_owned());
    let (client, driver) = Client::new(config, transport, TokioRuntime::default());
    drop(nexus_task::spawn(driver.run()));
    let workbench = workbench.clone();
    drop(nexus_task::spawn(async move {
        while let Some(side) = connections.next().await {
            answers(side, workbench.clone(), features.clone()).await;
        }
    }));
    while client.hello().is_none() {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    CoreWorkspace::new(client, "cs_1".into())
}

fn git(folder: &Path, args: &[&str]) -> String {
    let ran = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output();
    let ran = ran.expect("git");
    assert!(
        ran.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    String::from_utf8_lossy(&ran.stdout).trim().to_owned()
}

fn write(folder: &Path, path: &str, content: impl AsRef<[u8]>) {
    let file = folder.join(path);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
    std::fs::write(file, content).expect("a file");
}

fn value(answer: impl serde::Serialize) -> Value {
    serde_json::to_value(answer).expect("JSON")
}

impl Rig {
    async fn ask(&self, call: &str, args: Value) -> Result<Value, String> {
        let done = self.core.call(call, &args).await.expect("the server does this");
        done.map_err(String::from)
    }

    async fn get(&self, call: &str, args: Value) -> Value {
        self.ask(call, args).await.expect("an answer")
    }

    fn checkpoint(&self, seq: i64) {
        let name = nexus_workbench::changes_source::checkpoint_prefix("t1");
        nexus_workbench::git::checkpoint(&self.folder, &format!("{name}{seq:010}")).expect("a checkpoint");
    }
}

/// The two patches show the same files, letters and lines.
fn same_patch(ours: &Value, theirs: &nexus_workbench::Changes) {
    let (ours, cut) = (ours["diff"].as_str().expect("a patch"), &ours["truncated"]);
    assert_eq!(cut, theirs.truncated);
    assert_eq!(
        status_of_diff(ours),
        status_of_diff(&theirs.diff),
        "{ours}\n---\n{}",
        theirs.diff
    );
    assert_eq!(
        parse_lines(ours),
        parse_lines(&theirs.diff),
        "{ours}\n---\n{}",
        theirs.diff
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_file_list_and_the_search_are_the_workbenchs() {
    let rig = rig().await;
    let listed = nexus_workbench::files::list(&rig.folder).expect("a list");
    let (files, truncated) = (listed.files.to_vec(), listed.truncated);
    assert!(
        files.iter().any(|file| file == "src/né w.txt") && files.len() > 4,
        "{files:?}"
    );
    let ours = rig.get("wb_files", json!({"threadId": "t1"})).await;
    let mut there: Vec<String> = serde_json::from_value(ours["files"].clone()).expect("paths");
    let mut files: Vec<String> = files
        .into_iter()
        .filter(|file| rig.folder.join(file).exists())
        .collect();
    there.sort();
    files.sort();
    assert_eq!((there, &ours["truncated"]), (files, &json!(truncated)));

    for (query, case) in [("needle", false), ("needle", true), ("line_", true), ("nowhere", false)] {
        let ours = rig
            .get(
                "wb_file_search",
                json!({"threadId": "t1", "query": query, "caseSensitive": case}),
            )
            .await;
        let theirs = nexus_workbench::project_files::search(&rig.folder, query, case).expect("a search");
        assert_eq!(ours, value(theirs), "{query}");
    }
    for query in [" ", "two\nlines"] {
        let args = json!({"threadId": "t1", "query": query, "caseSensitive": false});
        let theirs = nexus_workbench::project_files::search(&rig.folder, query, false).expect_err("refused");
        assert_eq!(rig.ask("wb_file_search", args).await, Err(theirs));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_opens_as_the_workbench_reads_it() {
    use nexus_workbench::{output_files, output_media, project_files};
    let rig = rig().await;
    let long = "é and more\n".repeat(110_000);
    write(&rig.folder, "long.txt", &long);
    let picture: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
    write(&rig.folder, "big.png", &picture);
    write(&rig.folder, "book.pdf", b"%PDF-1.4 \xff");
    write(&rig.folder, "sheet.xlsx", b"PK\x03\x04\0");
    write(&rig.folder, "clip.mp4", b"\0\0\0 ftyp");
    let absolute = rig.folder.join("src/main.rs").to_string_lossy().into_owned();
    let outside = rig
        .folder
        .with_file_name("elsewhere.txt")
        .to_string_lossy()
        .into_owned();
    let paths = [
        "src/main.rs",
        "README.md",
        "src/né w.txt",
        "empty",
        "logo.png",
        "big.png",
        "book.pdf",
        "sheet.xlsx",
        "clip.mp4",
        "long.txt",
        &absolute,
        &outside,
    ];
    for path in paths {
        for offset in [None, Some(0)] {
            let args = json!({"threadId": "t1", "path": path, "offset": offset});
            let theirs = match offset {
                None => output_files::read(&rig.folder, path),
                Some(offset) => output_files::read_piece(&rig.folder, path, offset),
            };
            let mut theirs = theirs.expect("read");
            theirs.path = plain(theirs.path);
            assert_eq!(
                rig.get("wb_file_preview", args).await,
                value(theirs),
                "{path} {offset:?}"
            );
        }
    }
    let copy = json!({"threadId": "t1", "path": "sheet.xlsx", "copy": true});
    let copy = rig.get("wb_file_preview", copy).await;
    let mut theirs = output_files::read_copy(&rig.folder, "sheet.xlsx", None).expect("a copy");
    theirs.path = plain(theirs.path);
    assert_eq!(copy, value(theirs));
    let piece = json!({"threadId": "t1", "path": "big.png", "offset": 70_000});
    let piece = rig.get("wb_file_preview", piece).await;
    assert_eq!(piece["data"], STANDARD.encode(&picture[70_000..]));

    let text = rig
        .get("wb_file_read", json!({"threadId": "t1", "path": "src/main.rs"}))
        .await;
    assert_eq!(
        text,
        value(project_files::read(&rig.folder, "src/main.rs").expect("text"))
    );

    for path in ["big.png", "clip.mp4"] {
        let ours = rig
            .get("wb_file_media", json!({"threadId": "t1", "path": path, "offset": 3}))
            .await;
        let theirs = output_media::read(&rig.folder, path, 3).expect("a piece");
        assert_eq!(
            (&ours["data"], &ours["size"]),
            (&json!(theirs.data), &json!(theirs.size))
        );
        assert_eq!(
            (&ours["mediaType"], &ours["status"]),
            (&json!(theirs.media_type), &json!("ready"))
        );
    }
    for (call, path) in [
        ("wb_file_preview", "nowhere.txt"),
        ("wb_file_media", "nowhere.png"),
        ("wb_file_media", "README.md"),
        ("wb_file_media", "/elsewhere.png"),
    ] {
        let ours = rig
            .ask(call, json!({"threadId": "t1", "path": path, "offset": 0}))
            .await;
        let expected = match (call, path) {
            (_, "README.md") => output_media::NOT_MEDIA,
            (_, "/elsewhere.png") => output_media::OUTSIDE_PROJECT,
            _ => output_files::MISSING,
        };
        assert_eq!(ours, Err(expected.to_owned()), "{path}");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_out_of_the_folder_is_an_outside_file() {
    let rig = rig().await;
    std::os::unix::fs::symlink("../elsewhere.txt", rig.folder.join("out.txt")).expect("a link");
    std::os::unix::fs::symlink("../elsewhere.txt", rig.folder.join("out.png")).expect("a link");
    let shown = rig
        .get("wb_file_preview", json!({"threadId": "t1", "path": "out.txt"}))
        .await;
    assert_eq!(
        (&shown["text"], &shown["outsideProject"]),
        (&json!("outside\n"), &json!(true))
    );
    let shown = rig
        .ask(
            "wb_file_media",
            json!({"threadId": "t1", "path": "out.png", "offset": 0}),
        )
        .await;
    assert_eq!(shown, Err(nexus_workbench::output_media::OUTSIDE_PROJECT.into()));
    let args = json!({"threadId": "t1", "path": "out.txt", "expected": "outside\n", "text": "mine\n"});
    assert_eq!(
        rig.ask("wb_file_write", args).await,
        Err(nexus_workbench::output_files::NOT_IN_PROJECT.into())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_never_writes_over_what_the_person_did_not_see() {
    let rig = rig().await;
    let save =
        |expected: &str, text: &str| json!({"threadId": "t1", "path": "README.md", "expected": expected, "text": text});
    assert_eq!(
        rig.ask("wb_file_write", save("# Hello\n", "# Bye\n")).await,
        Ok(Value::Null)
    );
    let read = || std::fs::read_to_string(rig.folder.join("README.md")).expect("the file");
    assert_eq!(read(), "# Bye\n");
    let refused = rig.ask("wb_file_write", save("# Hello\n", "# Again\n")).await;
    assert_eq!(refused, Err(nexus_workbench::output_files::CHANGED_ON_DISK.into()));
    assert_eq!(read(), "# Bye\n");
    // Larger than the server takes in one write, so the machine does it the old way.
    let large = "x".repeat(LIMIT as usize + 1);
    assert!(rig.core.call("wb_file_write", &save("# Bye\n", &large)).await.is_none());
    assert_eq!(read(), "# Bye\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_changes_are_the_same_as_in_gits_own_patch() {
    let rig = rig().await;
    let first = git(&rig.folder, &["rev-parse", "HEAD"]);
    let commit = json!({"kind": "commit", "id": first});
    git(&rig.folder, &["switch", "--quiet", "--create", "work"]);
    git(&rig.folder, &["commit", "--quiet", "-m", "New logo", "logo.png"]);
    for source in [json!({"kind": "uncommitted"}), json!({"kind": "branch"}), commit] {
        let ours = rig.get("wb_diff", json!({"threadId": "t1", "source": source})).await;
        let source: DiffSource = serde_json::from_value(source).expect("a source");
        same_patch(&ours, &rig.workbench.diff("t1", source).await.expect("a patch"));
    }

    rig.checkpoint(0);
    write(&rig.folder, "turn.txt", "one\n");
    write(&rig.folder, "README.md", "# Turn\n");
    rig.checkpoint(3);
    for turn in [None, Some(3)] {
        let ours = rig.get("wb_changes", json!({"threadId": "t1", "turn": turn})).await;
        same_patch(&ours, &rig.workbench.changes("t1", turn).await.expect("a patch"));
        assert!(ours["diff"].as_str().is_some_and(|patch| patch.contains("turn.txt")));
    }
    let args = json!({"threadId": "t1", "turn": 3});
    let theirs = rig.workbench.turn_files("t1", 3).await.expect("files");
    assert_eq!(rig.get("wb_turn_files", args).await, value(theirs));
    assert_eq!(rig.get("wb_changed_turns", json!({"threadId": "t1"})).await, json!([3]));
    assert!(
        rig.ask("wb_changes", json!({"threadId": "t1", "turn": 2}))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_git_state_and_its_actions_are_the_workbenchs() {
    let rig = rig().await;
    let one = json!({"threadId": "t1"});
    let theirs = async || value(rig.workbench.git_state("t1", None).await.expect("a state"));
    assert_eq!(rig.get("wb_git_state", one.clone()).await, theirs().await);
    let targets = rig.workbench.diff_targets("t1").await.expect("targets");
    assert_eq!(rig.get("wb_diff_targets", one.clone()).await, value(targets));

    let made = rig
        .get("wb_branch_create", json!({"threadId": "t1", "branch": "work"}))
        .await;
    assert_eq!((&made["branch"], &made), (&json!("work"), &theirs().await));
    let targets = rig.workbench.diff_targets("t1").await.expect("targets");
    assert_eq!(rig.get("wb_diff_targets", one.clone()).await, value(targets));
    let commit = |message: &str, push: bool| json!({"threadId": "t1", "message": message, "push": push});
    let state = rig.get("wb_commit", commit("Second", false)).await;
    assert_eq!((&state["uncommitted"]["files"], &state), (&json!(0), &theirs().await));
    let words = |call: &str, args| {
        let call = call.to_owned();
        let rig = &rig;
        async move { rig.ask(&call, args).await.expect_err("a refusal") }
    };
    assert_eq!(words("wb_commit", commit("Third", false)).await, "Nothing to commit.");
    assert_eq!(words("wb_commit", commit(" ", false)).await, "Write a commit message.");

    // A push with no remote says git's words, and a push with one goes through though nothing is left to commit.
    let theirs_said = rig.workbench.commit("t1", None, "", true).await.expect_err("no remote");
    assert_eq!(words("wb_commit", commit("Third", true)).await, theirs_said);
    let remote = rig.folder.with_file_name("remote.git");
    git(&rig.folder, &["init", "--quiet", "--bare", &remote.to_string_lossy()]);
    git(&rig.folder, &["remote", "add", "origin", &remote.to_string_lossy()]);
    let state = rig.get("wb_commit", commit("Third", true)).await;
    assert_eq!(
        (&state["upstream"]["name"], &state),
        (&json!("origin/work"), &theirs().await)
    );

    let state = rig
        .get("wb_switch_branch", json!({"threadId": "t1", "branch": "main"}))
        .await;
    assert_eq!(state["branch"], "main");
    // Nothing to pull from.
    let theirs_said = rig.workbench.pull("t1", None, false).await.expect_err("no upstream");
    assert_eq!(
        words("wb_git_pull", json!({"threadId": "t1", "rebase": false})).await,
        theirs_said
    );
    git(&rig.folder, &["remote", "set-url", "origin", "/nowhere"]);
    // The view asks for a fetch by itself, so one that fails is no error.
    assert_eq!(rig.get("wb_git_fetch", one).await, theirs().await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rebase_that_conflicts_names_its_files() {
    let rig = rig().await;
    let (folder, remote) = (&rig.folder, rig.folder.with_file_name("remote.git"));
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "-m", "All"]);
    git(folder, &["init", "--quiet", "--bare", &remote.to_string_lossy()]);
    git(folder, &["remote", "add", "origin", &remote.to_string_lossy()]);
    write(folder, "README.md", "# Theirs\n");
    git(folder, &["commit", "--quiet", "-am", "Theirs"]);
    git(folder, &["push", "--quiet", "-u", "origin", "main"]);
    git(folder, &["reset", "--quiet", "--hard", "HEAD~1"]);
    write(folder, "README.md", "# Mine\n");
    git(folder, &["commit", "--quiet", "-am", "Mine"]);
    let ours = rig.get("wb_git_pull", json!({"threadId": "t1", "rebase": true})).await;
    let theirs = rig.workbench.pull("t1", None, true).await.expect("a pull");
    assert_eq!((&ours["conflict"], &ours), (&json!(["README.md"]), &value(theirs)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_has_the_change_and_the_repositorys_style() {
    let rig = rig().await;
    let commit = json!({"threadId": "t1", "kind": Kind::Commit});
    let draft: Context = serde_json::from_value(rig.get("wb_draft_context", commit.clone()).await).expect("a draft");
    assert_eq!(
        (draft.branch.as_deref(), draft.subjects),
        (Some("main"), vec!["Start here".to_owned()])
    );
    assert!(!draft.cut && draft.diff.contains("+fn changed() {}"));
    let (old, new) = (draft.diff.find("b/src/main.rs"), draft.diff.find("b/src/né w.txt"));
    assert!(old.is_some() && old < new, "a new file comes last: {}", draft.diff);

    git(&rig.folder, &["checkout", "--quiet", "-b", "work"]);
    write(&rig.folder, ".github/pull_request_template.md", "## Why\n");
    git(&rig.folder, &["add", "--all"]);
    git(&rig.folder, &["commit", "--quiet", "-m", "Work"]);
    assert_eq!(
        rig.ask("wb_draft_context", commit).await,
        Err("Nothing to commit.".into())
    );
    let pull = json!({"threadId": "t1", "kind": Kind::PullRequest});
    let draft: Context = serde_json::from_value(rig.get("wb_draft_context", pull).await).expect("a draft");
    assert_eq!(
        (draft.base.as_deref(), draft.template.as_deref()),
        (Some("main"), Some("## Why\n"))
    );
    assert!(draft.diff.contains("b/src/moved.rs"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_commit_and_its_draft_take_only_the_named_files() {
    let rig = rig().await;
    let commit = json!({"threadId": "t1", "message": "Two", "push": false, "files": ["src/main.rs", "src/moved.rs"]});
    let draft = json!({"threadId": "t1", "kind": Kind::Commit, "files": ["src/main.rs", "src/moved.rs"]});
    // An older server would take every change, so the call goes another way.
    assert!(!rig.core.picks_files() && rig.core.call("wb_commit", &commit).await.is_none());
    assert_eq!(git(&rig.folder, &["log", "--format=%s"]), "Start here");

    let features = json!(["sessions", "fullWorkspace", "commitFiles"]);
    let core = core(&rig.workbench, features).await.expect("the server has it all");
    assert!(core.picks_files());
    let context = core.call("wb_draft_context", &draft).await.expect("this way");
    let context: Context = serde_json::from_value(context.expect("a draft")).expect("a draft");
    let has = |path: &str| context.diff.contains(path);
    assert!(has("b/src/main.rs") && has("b/src/moved.rs") && !has("logo.png") && !has("empty"));
    core.call("wb_commit", &commit)
        .await
        .expect("this way")
        .expect("a commit");
    let taken = git(&rig.folder, &["show", "--name-status", "--format=%s", "HEAD"]);
    let taken: Vec<&str> = taken.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(taken, ["Two", "M\tsrc/main.rs", "R100\tsrc/old name.rs\tsrc/moved.rs"]);
    let again = core.call("wb_commit", &commit).await.expect("this way");
    assert!(String::from(again.expect_err("no change")).starts_with("No change to commit in src/main.rs"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_way_takes_what_the_server_does_not_do() {
    let rig = rig().await;
    assert!(
        core(&rig.workbench, json!(["sessions", "workspace"])).await.is_none(),
        "an older server"
    );
    assert!(
        rig.core
            .call("wb_revert_preview", &json!({"threadId": "t1", "turn": 3}))
            .await
            .is_none()
    );
    let pull = json!({"threadId": "t1", "title": "A", "body": "", "footer": null});
    assert!(
        rig.core.call("wb_pull_request", &pull).await.is_none(),
        "the server has no such call"
    );
}
