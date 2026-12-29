//! Nexus stops while a new session makes its worktree, and the same start comes again. git itself is killed at that
//! point here, so each test meets what a stop really leaves.

use crate::support;

use std::path::{Path, PathBuf};

use nexus_workbench::event::{ThreadSummary, WbEvent};
use nexus_workbench::{Limits, NewThread, NewWorktree};
use support::{Setup, git, new_root, setup, turn_ends, wait_for};

/// Ends the `git worktree add` that runs a hook, or a filter in the checkout it starts, as SIGKILL does.
const KILL_FROM_HOOK: &str = "#!/bin/sh\nkill -9 $PPID\n";
const KILL_FROM_FILTER: &str = "kill -9 $(ps -o ppid= -p $PPID) $PPID; cat";

struct Start {
    s: Setup,
    repo: PathBuf,
    request: String,
}

impl Start {
    fn new(name: &str) -> Start {
        let s = setup(name, Limits::default());
        let repo = s.root.join("repo");
        std::fs::write(repo.join(".gitattributes"), "m.txt filter=stop\n").expect("attributes");
        std::fs::write(repo.join(".gitignore"), "*.log\n").expect("ignore");
        for file in ["a.txt", "m.txt", "z.txt"] {
            std::fs::write(repo.join(file), "one\n").expect("file");
        }
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "--quiet", "-m", "files"]);
        let request = uuid::Uuid::new_v4().to_string();
        Start { s, repo, request }
    }

    /// The person's start of one session, on the branch `fix`. Each try is the same request.
    async fn start(&self) -> Result<ThreadSummary, String> {
        let new = NewThread {
            worktree: Some(NewWorktree {
                branch: Some("fix".into()),
                base: Some("main".into()),
                ..NewWorktree::default()
            }),
            ..new_root(&self.s.project, "First prompt")
        };
        let started = self.s.workbench.create_thread_once(new, &self.request).await;
        started.map_err(|error| error.to_string())
    }

    /// A start that stops when both the branch and the folder are there.
    async fn stop_before_the_record(&self) {
        let hook = self.repo.join(".git/hooks/post-checkout");
        std::fs::create_dir_all(self.repo.join(".git/hooks")).expect("hooks");
        std::fs::write(&hook, KILL_FROM_HOOK).expect("hook");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&hook, mode).expect("mode");
        self.start().await.expect_err("it stopped");
        std::fs::remove_file(&hook).expect("hook");
        assert!(self.folder("fix").join("z.txt").exists(), "the folder is whole");
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.s.root.join("worktrees/repo").join(name)
    }

    /// The session starts on `branch`, whole, and has the person's message once.
    async fn starts_on(&self, branch: &str) {
        let session = self.start().await.expect("the same start again");
        let worktree = session.worktree.expect("a worktree");
        assert_eq!(
            (worktree.branch.as_str(), Path::new(&worktree.path)),
            (branch, self.folder(branch).as_path())
        );
        for file in ["a.txt", "m.txt", "z.txt"] {
            assert!(Path::new(&worktree.path).join(file).exists(), "{file}");
        }
        let events = wait_for(&self.s.workbench, &session.id, |events| turn_ends(events).len() == 1).await;
        let said = events
            .iter()
            .filter(|e| matches!(&e.event, WbEvent::User { text, .. } if text == "First prompt"));
        assert_eq!(said.count(), 1);
        assert_eq!(self.start().await.expect("once more").id, session.id);
    }

    async fn end(self) {
        self.s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

fn rev(repo: &Path, name: &str) -> String {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", name])
        .output()
        .expect("git");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[tokio::test]
async fn a_stop_after_the_branch_starts_again_on_it() {
    let start = Start::new("again-branch");
    // The checkout fails, and git takes the folder away. The branch stays.
    git(&start.repo, &["config", "filter.stop.smudge", "false"]);
    git(&start.repo, &["config", "filter.stop.required", "true"]);
    start.start().await.expect_err("it stopped");
    git(&start.repo, &["config", "--remove-section", "filter.stop"]);
    assert_eq!(rev(&start.repo, "fix"), rev(&start.repo, "main"));
    assert!(!start.folder("fix").exists());
    start.starts_on("fix").await;
    start.end().await;
}

#[tokio::test]
async fn a_stop_halfway_through_the_folder_leaves_it_and_starts_beside_it() {
    let start = Start::new("again-half");
    git(&start.repo, &["config", "filter.stop.smudge", KILL_FROM_FILTER]);
    start.start().await.expect_err("it stopped");
    git(&start.repo, &["config", "--remove-section", "filter.stop"]);
    assert!(start.folder("fix").exists() && !start.folder("fix").join("z.txt").exists());
    start.starts_on("fix-2").await;
    assert!(start.folder("fix").exists(), "nobody can tell what is in it");
    start.end().await;
}

#[tokio::test]
async fn a_stop_before_the_record_starts_again_in_its_place() {
    let start = Start::new("again-both");
    start.stop_before_the_record().await;
    start.starts_on("fix").await;
    start.end().await;
}

/// Work that somebody did in what the stop left stays, whatever kind it is.
#[tokio::test]
async fn work_in_what_the_stop_left_stays() {
    for work in ["commit", "file", "ignored"] {
        let start = Start::new(&format!("again-work-{work}"));
        start.stop_before_the_record().await;
        let folder = start.folder("fix");
        let file = folder.join(if work == "ignored" { "mine.log" } else { "mine.txt" });
        std::fs::write(&file, "mine\n").expect("work");
        if work == "commit" {
            git(&folder, &["add", "."]);
            git(&folder, &["commit", "--quiet", "-m", "mine"]);
        }
        let before = rev(&start.repo, "fix");
        start.starts_on("fix-2").await;
        assert_eq!(rev(&start.repo, "fix"), before, "{work}");
        assert_eq!(std::fs::read_to_string(&file).expect("kept"), "mine\n", "{work}");
        start.end().await;
    }
}

/// A branch of the person's own is refused each time, and stays.
#[tokio::test]
async fn a_persons_own_branch_is_refused() {
    let start = Start::new("again-own");
    git(&start.repo, &["branch", "fix", "main"]);
    let before = rev(&start.repo, "fix");
    for _ in 0..2 {
        let error = start.start().await.expect_err("their branch");
        assert!(error.contains("already exists"), "{error}");
    }
    assert_eq!(rev(&start.repo, "fix"), before);
    assert!(!start.folder("fix").exists());
    start.end().await;
}

/// Two sessions with the same first words, whose ids end in the same four digits, ask for one name. Nobody chose it, so
/// the second gets the next one.
#[tokio::test]
async fn a_name_that_nobody_chose_is_free_for_the_second_session_too() {
    let start = Start::new("again-same-name");
    let mut names = Vec::new();
    for request in [
        "11111111-1111-4111-8111-11111111c899",
        "22222222-2222-4222-8222-22222222c899",
    ] {
        let new = NewThread {
            worktree: Some(NewWorktree {
                base: Some("main".into()),
                ..NewWorktree::default()
            }),
            ..new_root(&start.s.project, "First prompt")
        };
        let session = start.s.workbench.create_thread_once(new, request).await;
        let worktree = session.expect("it starts").worktree.expect("a worktree");
        assert!(Path::new(&worktree.path).join("z.txt").exists());
        names.push(worktree.branch);
    }
    assert_eq!(names, ["nexus/first-prompt-c899", "nexus/first-prompt-c899-2"]);
    start.end().await;
}
