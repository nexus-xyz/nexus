//! A session here reads and changes its folder through this app's own engine, with the same answers as from the folder.

use std::path::PathBuf;

use nexus_workbench::api::Api;
use nexus_workbench::core_test::{Facts, PlayedSession};
use nexus_workbench::diff_source::{self, DiffSource};
use nexus_workbench::reply_stream::ReplyStreaming;
use nexus_workbench::{Config, GitState, Workbench, git, project_files};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::{GpuiHost, GpuiMachine, fixture_host};
use super::*;
use crate::machines::tests::until;

const SCOPE: &str = "gateway|local-workspace";

/// This app with one running session in a git folder.
struct App {
    host: Arc<GpuiHost>,
    api: Api,
    folder: PathBuf,
    workspace: LocalWorkspace,
    _session: PlayedSession,
    _root: tempfile::TempDir,
}

fn ran(folder: &Path, args: &[&str]) {
    let done = nexus_workbench::process::command("git")
        .args(args)
        .current_dir(folder)
        .status()
        .expect("git runs");
    assert!(done.success(), "git {args:?}");
}

impl App {
    fn new() -> App {
        let root = tempfile::tempdir().expect("a folder");
        let folder = root.path().join("project");
        std::fs::create_dir_all(&folder).expect("a folder");
        let folder = folder.canonicalize().expect("the folder");
        ran(&folder, &["init", "--quiet", "--initial-branch=main"]);
        for (name, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            ran(&folder, &["config", name, value]);
        }
        std::fs::write(folder.join("a.txt"), "one\ntwo\n").expect("a file");
        ran(&folder, &["add", "--all"]);
        ran(&folder, &["commit", "--quiet", "-m", "Start"]);
        std::fs::write(folder.join("a.txt"), "one\nTwo\n").expect("a file");
        std::fs::write(folder.join("new.txt"), "needle\n").expect("a file");

        let store = nexus_workbench::app_store::open(root.path(), true).expect("a store");
        let host = Arc::new(fixture_host(Arc::new(|| None)));
        host.swap_draft_scope(SCOPE, || {});
        let config = Config {
            scope: SCOPE.into(),
            ..Config::default()
        };
        let workbench = Workbench::new(store, host.clone(), config).expect("a workbench");
        let facts = Facts {
            id: "t1".into(),
            title: "t1".into(),
            scope: SCOPE.into(),
            folder: folder.clone(),
            ..Facts::default()
        };
        let session = workbench.play_session(&facts, &[]).expect("a session");
        let machine = GpuiMachine {
            host: host.clone(),
            home: root.path().to_path_buf(),
        };
        App {
            api: Api::new(workbench, Arc::new(machine)),
            workspace: LocalWorkspace {
                logs: host.session_logs.clone(),
                runtime: tokio::runtime::Handle::current(),
                thread: "t1".into(),
            },
            host,
            folder,
            _session: session,
            _root: root,
        }
    }

    /// The engine is up.
    async fn serves(&self) {
        let runtime = tokio::runtime::Handle::current();
        self.host.follow_sessions(ReplyStreaming::Word, |logs, tell| {
            logs.serve_here(self.api.clone(), &runtime, tell);
        });
        until("the engine", || self.workspace.core().is_some()).await;
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.host.session_logs.close();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_here_reads_its_folder_through_the_engine() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    app.serves().await;
    let (dir, workspace) = (&app.folder, &app.workspace);

    let (mut files, cut) = workspace.files().await.expect("the files");
    files.sort();
    assert_eq!((files, cut), (vec!["a.txt".to_owned(), "new.txt".to_owned()], false));

    let found = workspace.search("NEEDLE", false).await.expect("matches");
    let here = project_files::search(dir, "NEEDLE", false).expect("matches");
    assert_eq!(
        serde_json::to_value(found).expect("JSON"),
        serde_json::to_value(here).expect("JSON")
    );

    let patch = workspace.diff(&ChangesSource::Uncommitted).await.expect("a patch");
    let here = diff_source::diff(dir, &DiffSource::Uncommitted, None).expect("a patch");
    assert_eq!(patch.1, here.1);
    for line in ["-two", "+Two", "+needle"] {
        let has = |patch: &str| patch.lines().any(|one| one == line);
        assert!(has(&patch.0) && has(&here.0), "{line} in {}", patch.0);
    }

    let facts = workspace.git_facts().await.expect("the facts");
    assert_eq!(facts.uncommitted, git::uncommitted(dir).ok());
    assert_eq!(facts.targets.commits, diff_source::commits(dir, 50).expect("commits"));
    assert!(facts.turns.is_empty());

    let preview = workspace.preview(dir, "a.txt").await.expect("the file");
    assert_eq!(
        serde_json::to_value(preview).expect("JSON"),
        serde_json::to_value(output_files::read(dir, "a.txt").expect("the file")).expect("JSON")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_and_a_commit_go_through_the_engine() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    app.serves().await;
    let (dir, workspace) = (&app.folder, &app.workspace);

    let old = workspace.write("a.txt", "one\ntwo\n", "mine\n").await;
    let refused = old.expect("an answer").expect_err("the text on disk is another");
    assert_eq!(
        refused,
        output_files::write(dir, "a.txt", "one\ntwo\n", "mine\n").expect_err("the same")
    );
    let saved = workspace.write("a.txt", "one\nTwo\n", "mine\n").await;
    saved.expect("an answer").expect("saved");
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).expect("the file"), "mine\n");

    let commit = || workspace.change::<GitState>("wb_commit", json!({ "message": "Mine", "push": false }));
    let after = commit().await.expect("an answer").expect("committed");
    assert_eq!(after.uncommitted.expect("a repository").files, 0);
    let subject = &diff_source::commits(dir, 1).expect("commits")[0].subject;
    assert_eq!(subject, "Mine");
    // Git's own words.
    let nothing = commit().await.expect("an answer").expect_err("nothing to take");
    assert_eq!(nothing, "Nothing to commit.");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_the_engine_the_older_way_is_asked() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    assert!(app.workspace.files().await.is_none());
    assert!(app.workspace.git_facts().await.is_none());
    let commit = app.workspace.change::<Value>("wb_commit", json!({ "message": "Mine" }));
    assert!(commit.await.is_none());

    // The engine has no such session: nothing was done.
    app.serves().await;
    let other = LocalWorkspace {
        thread: "t2".into(),
        ..app.workspace.clone()
    };
    let commit = other.change::<Value>("wb_commit", json!({ "message": "Mine" }));
    assert!(commit.await.is_none());
    assert_eq!(diff_source::commits(&app.folder, 9).expect("commits").len(), 1);
}

/// What a watch does when the engine did not take its change.
fn older_way() -> nexus_pull_requests::watch::Changed {
    Box::pin(async { Err("the older way".to_owned()) })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pull_request_watch_changes_a_session_through_the_engine() {
    use crate::pr_watch::on_engine;
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    let link = "https://github.com/owner/name/pull/7";
    let attach = |engine: Option<LocalWorkspace>| {
        on_engine(engine, "wb_attach_pull_requests", json!({ "urls": [link] }), older_way)
    };
    let pulls = || {
        let mut threads = app.api.workbench().threads().expect("the sessions");
        let thread = threads.pop().expect("the session");
        (
            thread.pulls().into_iter().map(str::to_owned).collect::<Vec<_>>(),
            thread.aside.settled_at,
        )
    };
    let older = Err("the older way".to_owned());
    assert_eq!(attach(None).await, older);
    assert_eq!(attach(Some(app.workspace.clone())).await, older, "no engine yet");

    app.serves().await;
    assert_eq!(attach(Some(app.workspace.clone())).await, Ok(()));
    assert_eq!(pulls(), (vec![link.to_owned()], None));
    let args = json!({ "number": 7, "archive": false });
    let merged = on_engine(Some(app.workspace.clone()), "wb_settle_merged", args, older_way);
    assert_eq!(merged.await, Ok(()));
    assert!(pulls().1.is_some(), "the session is settled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_projects_commands_are_saved_through_the_engine() {
    use crate::core_workspace::save_project_commands;
    use nexus_workbench::scripts::ProjectScript;
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    app.serves().await;
    // The session has no project, and works in `app.folder`.
    let folder = app._root.path().join("website");
    std::fs::create_dir(&folder).expect("a folder");
    let folder = folder.to_string_lossy().into_owned();
    let project = app.api.project_add(folder, true).await.expect("a project").id;
    let script = |name: &str| ProjectScript {
        id: name.to_lowercase(),
        name: name.into(),
        command: "npm run dev".into(),
        shortcut: Some("Mod+Alt+KeyD".into()),
    };
    let save = |scripts: Vec<ProjectScript>| {
        let engine = app.host.session_logs.client().expect("the engine");
        save_project_commands(engine, project.clone(), scripts)
    };
    let saved = save(vec![script("Dev")]).await.expect("an answer").expect("saved");
    assert_eq!(saved, [script("Dev")]);
    let kept = app.api.project_scripts(project.clone()).await;
    assert_eq!(kept, Ok(saved));

    // Two of one key: the workbench says why.
    let twice = vec![script("Dev"), script("Test")];
    let refused = save(twice.clone()).await.expect("an answer").expect_err("refused");
    let here = app.api.project_scripts_set(project.clone(), twice).await;
    assert_eq!(Err(String::from(refused)), here);
}

/// The editor watches the file that the path leads to.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_linked_file_is_named_by_where_it_is() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new();
    app.serves().await;
    std::os::unix::fs::symlink("a.txt", app.folder.join("link.txt")).expect("a link");
    let preview = app.workspace.preview(&app.folder, "link.txt").await.expect("the file");
    assert_eq!(preview.path, app.folder.join("a.txt").to_string_lossy());
    assert_eq!(preview.text.as_deref(), Some("one\nTwo\n"));
}
