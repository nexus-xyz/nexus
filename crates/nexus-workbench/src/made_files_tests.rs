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

    fn read(&self) -> Result<(Vec<RevertStep>, Vec<String>)> {
        let checkpoints = checkpoint_prefix("t");
        let plan = PlanBack {
            dir: self.dir().to_path_buf(),
            target: format!("{checkpoints}{:010}", 0),
            checkpoints,
            made: made(&self.1, 0, self.dir()),
        };
        plan.read()
    }

    /// The new files that go and those that stay, on the way back to event 0.
    fn back(&self) -> (Vec<String>, Vec<String>) {
        let (steps, stays) = self.read().expect("read");
        let goes = steps.iter().filter(|step| !step.kept).map(|step| step.path.clone());
        (goes.collect(), stays)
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
    let refused = session.read().expect_err("the person's file is in the way");
    let mine = Path::new("old.txt").join("mine.txt");
    assert!(
        refused.starts_with(&format!("{} is where old.txt must", mine.display())),
        "{refused}"
    );
    std::fs::remove_file(dir.join(mine)).expect("moved");
    session.write("folder", "person\n");
    let refused = session.read().expect_err("the person's file is in the way");
    assert!(refused.starts_with("folder is where folder/in.txt must"), "{refused}");
}
