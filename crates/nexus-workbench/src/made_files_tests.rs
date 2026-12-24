use serde_json::json;

use super::*;
use crate::event::TurnStatus;

/// A session's folder and log. Its checkpoints are at events 0, 10 and 20.
struct Session(tempfile::TempDir, Vec<StoredEvent>);

impl Session {
    fn new() -> Self {
        let session = Session(tempfile::tempdir().expect("a folder"), vec![]);
        git::git(session.dir(), &["init", "--quiet"]).expect("git");
        session.write("old.txt", "old\n");
        session.checkpoint(0);
        session
    }

    fn dir(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir().join(name), text).expect("a file");
    }

    fn checkpoint(&self, seq: i64) {
        git::checkpoint(self.dir(), &format!("{}{seq:010}", checkpoint_prefix("t"))).expect("a checkpoint");
    }

    fn log(&mut self, seq: i64, event: WbEvent) {
        let thread_id = "t".to_owned();
        self.1.push(StoredEvent {
            thread_id,
            seq,
            at: 0,
            event,
        });
    }

    /// The agent's call `name` on `path`, and its answer.
    fn calls(&mut self, seq: i64, name: &str, path: &str, is_error: bool) {
        let id = format!("{name}-{path}-{seq}");
        let call = WbEvent::Tool {
            id: id.clone(),
            name: name.into(),
            input: json!({"file_path": path}),
            parent: None,
        };
        self.log(seq, call);
        let answer = WbEvent::ToolResult {
            id,
            output: String::new(),
            images: vec![],
            is_error,
            truncated: false,
            parent: None,
        };
        self.log(seq, answer);
    }

    fn ends(&mut self, seq: i64) {
        self.checkpoint(seq);
        let turn_id = format!("tu_{seq}");
        self.log(
            seq,
            WbEvent::TurnEnd {
                turn_id,
                status: TurnStatus::Completed,
                cost_usd: None,
                duration_ms: 1,
                error: None,
                cursor: None,
            },
        );
    }

    fn plan(&self) -> PlanBack {
        let checkpoints = checkpoint_prefix("t");
        PlanBack {
            dir: self.dir().to_path_buf(),
            target: format!("{checkpoints}{:010}", 0),
            copy: format!("{checkpoints}0000000099k1"),
            checkpoints,
            made: made(&self.1, 0, self.dir()),
            put: None,
        }
    }

    /// Takes back the restore that [`Session::plan`] did.
    fn undo(&self) -> PlanBack {
        let Self(_, events) = self;
        let PlanBack { target, copy, .. } = self.plan();
        PlanBack::undo("t", self.dir().to_path_buf(), copy, target, events)
    }

    fn read(&self) -> Result<Going> {
        self.plan().read()
    }

    fn text(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir().join(name)).ok()
    }

    /// The new files that go and those that stay, on the way back to event 0.
    fn back(&self) -> (Vec<String>, Vec<String>) {
        let Going { steps, stayed, .. } = self.read().expect("read");
        let goes = steps.iter().filter(|step| !step.kept).map(|step| step.path.clone());
        (goes.collect(), stayed)
    }
}

#[test]
fn only_what_the_agent_made_and_nobody_changed_goes() {
    let mut session = Session::new();
    let whole = session.dir().join("whole.txt").to_string_lossy().into_owned();
    // The first turn, up to event 10.
    for name in [
        "made.txt",
        "edited.txt",
        "changed.txt",
        "changed-between.txt",
        "whole.txt",
    ] {
        session.write(name, "agent\n");
        let path = if name == "whole.txt" { whole.as_str() } else { name };
        session.calls(3, "Write", path, false);
    }
    for name in ["by-a-command.txt", "read-first.txt", "refused.txt", "overwritten.txt"] {
        session.write(name, "somebody\n");
    }
    session.calls(4, "Read", "read-first.txt", false);
    session.calls(5, "Write", "read-first.txt", false);
    session.calls(6, "Write", "refused.txt", true);
    session.ends(10);
    // The second one, up to event 20. The person changed a file before it.
    session.write("changed-between.txt", "person\n");
    session.write("edited.txt", "agent, twice\n");
    session.calls(13, "Edit", "edited.txt", false);
    session.write("overwritten.txt", "agent\n");
    session.calls(14, "Write", "overwritten.txt", false);
    session.ends(20);
    session.write("changed.txt", "person\n");
    session.write("mine.txt", "person\n");
    session.write("old.txt", "new\n");

    let (goes, stays) = session.back();
    assert_eq!(goes, ["edited.txt", "made.txt", "whole.txt"]);
    assert_eq!(
        stays,
        [
            "by-a-command.txt",
            "changed-between.txt",
            "changed.txt",
            "mine.txt",
            "overwritten.txt",
            "read-first.txt",
            "refused.txt",
        ]
    );
}

#[test]
fn a_call_that_names_no_file_in_the_folder_shows_nothing() {
    let dir = Path::new(if cfg!(windows) { "C:\\work" } else { "/work" });
    for path in ["../a.txt", "/elsewhere/a.txt", "sub/../a.txt", "", "."] {
        assert_eq!(inside(path, dir), None, "{path}");
    }
    assert_eq!(inside("./sub/a.txt", dir), Some("sub/a.txt".into()));
}

#[test]
fn a_file_of_a_turn_that_did_not_end_stays() {
    let mut session = Session::new();
    session.write("made.txt", "agent\n");
    session.calls(3, "Write", "made.txt", false);
    assert_eq!(session.back(), (vec![], vec!["made.txt".to_owned()]));
}

#[test]
fn a_file_that_stays_is_never_written_over() {
    let mut session = Session::new();
    let dir = session.dir().to_path_buf();
    std::fs::create_dir(dir.join("folder")).expect("a folder");
    session.write("folder/in.txt", "old\n");
    session.checkpoint(0);
    // The agent made a folder of `old.txt`, and a file of `folder`. Both go, so both old files can come back.
    std::fs::remove_file(dir.join("old.txt")).expect("gone");
    std::fs::remove_dir_all(dir.join("folder")).expect("gone");
    std::fs::create_dir(dir.join("old.txt")).expect("a folder");
    for path in ["old.txt/new.txt", "folder"] {
        session.write(path, "agent\n");
        session.calls(3, "Write", path, false);
    }
    session.ends(10);
    let goes = ["folder".to_owned(), "old.txt/new.txt".to_owned()];
    assert_eq!(session.back(), (goes.to_vec(), vec![]));

    session.write("old.txt/mine.txt", "person\n");
    let refused = session.read().err().expect("the person's file is in the way");
    let mine = Path::new("old.txt").join("mine.txt");
    assert!(
        refused.starts_with(&format!("{} is where old.txt must", mine.display())),
        "{refused}"
    );
    std::fs::remove_file(dir.join(mine)).expect("moved");
    session.write("folder", "person\n");
    let refused = session.read().err().expect("the person's file is in the way");
    assert!(refused.starts_with("folder is where folder/in.txt must"), "{refused}");
}

/// Also when the log names its path as a file that the agent wrote.
#[test]
fn a_repository_in_the_folder_stays_whoever_made_it() {
    let mut session = Session::new();
    let dir = session.dir().to_path_buf();
    let repository = |name: &str| {
        let root = dir.join(name);
        std::fs::create_dir_all(&root).expect("a folder");
        let run = |args: &[&str]| git::git(&root, args).expect("git");
        run(&["init", "--quiet"]);
        std::fs::write(root.join("work.txt"), "not pushed\n").expect("a file");
        run(&["add", "."]);
        let name = ["-c", "user.name=t", "-c", "user.email=t@t.invalid"];
        run(&[&name[..], &["commit", "--quiet", "-m", "one"]].concat());
        std::fs::write(root.join("draft.txt"), "not committed\n").expect("a file");
    };
    repository("clone");
    repository("deep/clone");
    let main = dir.join("clone");
    git::git(&main, &["worktree", "add", "--quiet", "../tree"]).expect("a worktree");
    for path in ["clone", "deep/clone", "tree", "clone/work.txt", "clone/draft.txt"] {
        session.calls(3, "Write", path, false);
    }
    session.write("made.txt", "agent\n");
    session.calls(4, "Write", "made.txt", false);
    session.ends(10);

    let target = format!("{}{:010}", checkpoint_prefix("t"), 0);
    let Going { steps, stayed, .. } = session.read().expect("read");
    assert_eq!(stayed, ["clone", "deep/clone", "tree"]);
    git::take_steps(&dir, &target, &steps).expect("back");
    assert!(!dir.join("made.txt").exists());
    for path in ["clone/.git", "clone/draft.txt", "deep/clone/draft.txt", "tree/work.txt"] {
        assert!(dir.join(path).exists(), "{path}");
    }
}

/// `old.txt` was in a folder that is a repository now. git would write into it.
#[test]
fn nothing_is_written_into_a_repository_that_came_since() {
    let mut session = Session::new();
    let dir = session.dir().to_path_buf();
    std::fs::create_dir(dir.join("folder")).expect("a folder");
    session.write("folder/old.txt", "old\n");
    session.checkpoint(0);
    session.write("folder/old.txt", "person\n");
    let folder = dir.join("folder");
    let run = |args: &[&str]| git::git(&folder, args).expect("git");
    run(&["init", "--quiet"]);
    run(&["add", "."]);
    run(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t.invalid",
        "commit",
        "--quiet",
        "-m",
        "one",
    ]);
    session.ends(10);
    let refused = session.read().err().expect("the repository is in the way");
    assert!(refused.starts_with("folder is where folder/old.txt must"), "{refused}");
}

/// `old.txt` was in a folder that is a link now, to one that has an `old.txt` too.
#[cfg(unix)]
#[tokio::test]
async fn nothing_is_written_where_a_link_came_since() {
    let mut session = Session::new();
    let dir = session.dir().to_path_buf();
    std::fs::create_dir(dir.join("folder")).expect("a folder");
    session.write("folder/old.txt", "old\n");
    session.checkpoint(0);
    std::fs::remove_dir_all(dir.join("folder")).expect("gone");
    let outside = tempfile::tempdir().expect("a folder");
    std::fs::write(outside.path().join("old.txt"), "outside\n").expect("a file");
    std::os::unix::fs::symlink(outside.path(), dir.join("folder")).expect("a link");
    session.ends(10);
    let refused = session.plan().take(true).await.expect_err("the link is in the way");
    assert!(refused.starts_with("folder is where folder/old.txt must"), "{refused}");
    assert_eq!(session.text("folder/old.txt").as_deref(), Some("outside\n"));
}

#[cfg(unix)]
#[test]
fn a_link_stays_and_nothing_goes_through_one() {
    let mut session = Session::new();
    let dir = session.dir().to_path_buf();
    let outside = tempfile::tempdir().expect("a folder");
    std::fs::write(outside.path().join("a.txt"), "outside\n").expect("a file");
    std::os::unix::fs::symlink(outside.path(), dir.join("folder-link")).expect("a link");
    std::os::unix::fs::symlink(outside.path().join("a.txt"), dir.join("file-link")).expect("a link");
    for path in ["folder-link", "file-link", "folder-link/a.txt"] {
        session.calls(3, "Write", path, false);
    }
    session.ends(10);
    assert_eq!(
        session.back(),
        (vec![], vec!["file-link".to_owned(), "folder-link".to_owned()])
    );
    assert!(outside.path().join("a.txt").exists());
}

#[tokio::test]
async fn what_goes_or_is_written_over_is_in_a_copy() {
    let mut session = Session::new();
    session.write("made.txt", "agent\n");
    session.calls(3, "Write", "made.txt", false);
    session.ends(10);
    session.write("old.txt", "person\n");
    let copies = || git::refs(session.dir(), &session.plan().copy).expect("checkpoints");
    let back = WentBack {
        files: 2,
        stayed: vec![],
    };
    assert_eq!(session.plan().take(false).await, Ok(back.clone()));
    assert_eq!(copies(), Vec::<String>::new(), "it only counts");
    assert_eq!(session.plan().take(true).await, Ok(back));
    assert_eq!(
        (session.text("old.txt").as_deref(), session.text("made.txt")),
        (Some("old\n"), None)
    );
    let copy = copies().pop().expect("a copy");
    for (name, text) in [("old.txt", "person"), ("made.txt", "agent")] {
        assert_eq!(
            git::git(session.dir(), &["show", &format!("{copy}:{name}")]).as_deref(),
            Ok(text)
        );
    }
}

#[tokio::test]
async fn without_a_copy_nothing_changes() {
    let session = Session::new();
    session.write("old.txt", "person\n");
    let mut plan = session.plan();
    plan.copy = "refs/nexus/not a name".into();
    let refused = plan.take(true).await.expect_err("no copy");
    assert!(refused.starts_with("Nothing changed"), "{refused}");
    assert_eq!(session.text("old.txt").as_deref(), Some("person\n"));
}

/// The snapshot takes no ignored file and no big one, so neither is in the copy.
#[tokio::test]
async fn a_file_that_the_copy_cannot_hold_stays_as_it_is() {
    let session = Session::new();
    for name in [".env", "big.bin"] {
        session.write(name, "old\n");
    }
    session.checkpoint(0);
    session.write(".gitignore", ".env\n");
    session.write(".env", "person\n");
    let big = std::fs::File::create(session.dir().join("big.bin")).expect("a file");
    big.set_len(crate::checkpoint_scope::MAX_FILE + 1).expect("a big file");
    let stayed = [".env", ".gitignore", "big.bin"].map(String::from).to_vec();
    assert_eq!(session.plan().take(true).await, Ok(WentBack { files: 0, stayed }));
    assert_eq!(session.text(".env").as_deref(), Some("person\n"));
    let size = std::fs::metadata(session.dir().join("big.bin")).expect("a file").len();
    assert!(size > crate::checkpoint_scope::MAX_FILE);
}

#[tokio::test]
async fn taking_a_restore_back_puts_the_files_as_they_were() {
    let mut session = Session::new();
    session.write("gone.txt", "old\n");
    session.write("edited.txt", "old\n");
    session.write("kept.txt", "old\n");
    session.checkpoint(0);
    for name in ["gone.txt", "edited.txt", "kept.txt"] {
        std::fs::remove_file(session.dir().join(name)).expect("gone");
    }
    session.write("made.txt", "agent\n");
    session.calls(3, "Write", "made.txt", false);
    session.ends(10);
    session.write("old.txt", "person\n");
    session.plan().take(true).await.expect("restored");
    assert_eq!(session.text("gone.txt").as_deref(), Some("old\n"));
    // Since then, the person changed one that the restore brought back, and one more, and made one.
    session.write("edited.txt", "person\n");
    session.write("old.txt", "since\n");
    session.write("since.txt", "since\n");
    let undo = session.undo();
    let copy = undo.copy.clone();
    let back = undo.take(true).await.expect("taken back");
    let stayed = ["edited.txt", "since.txt"].map(String::from).to_vec();
    assert_eq!(back, WentBack { files: 4, stayed });
    let text = |name: &str| session.text(name);
    assert_eq!((text("gone.txt"), text("kept.txt")), (None, None));
    assert_eq!(text("made.txt").as_deref(), Some("agent\n"));
    assert_eq!(text("old.txt").as_deref(), Some("person\n"));
    assert_eq!(text("edited.txt").as_deref(), Some("person\n"));
    assert_eq!(text("since.txt").as_deref(), Some("since\n"));
    let held = git::git(session.dir(), &["show", &format!("{copy}:old.txt")]);
    assert_eq!(held.as_deref(), Ok("since"), "what it wrote over is in a copy too");
}

/// The first copy could not hold `mine.txt`, for git ignored it. The restore brought the older `.gitignore` back, so now
/// it looks like a file that came with the restore.
#[tokio::test]
async fn taking_a_restore_back_never_deletes_what_the_copy_could_not_hold() {
    let session = Session::new();
    session.write("mine.txt", "mine\n");
    session.write(".gitignore", "other\n");
    session.checkpoint(0);
    session.write(".gitignore", "mine.txt\n");
    let back = session.plan().take(true).await.expect("restored");
    assert_eq!(
        back,
        WentBack {
            files: 1,
            stayed: vec!["mine.txt".into()]
        }
    );
    session.undo().take(true).await.expect("taken back");
    assert_eq!(session.text(".gitignore").as_deref(), Some("mine.txt\n"));
    assert_eq!(session.text("mine.txt").as_deref(), Some("mine\n"));
}
