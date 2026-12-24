use serde_json::json;

use super::*;
use crate::changes_source::checkpoint_prefix;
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

    /// The new files that go and those that stay, on the way back to event 0.
    fn back(&self) -> (Vec<String>, Vec<String>) {
        let target = format!("{}{:010}", checkpoint_prefix("t"), 0);
        let mut steps = git::revert_steps(self.dir(), &target).expect("steps");
        let names = git::refs(self.dir(), &checkpoint_prefix("t")).expect("checkpoints");
        let made = made(&self.1, 0, self.dir());
        let stays = keep_others(self.dir(), &names, &mut steps, &made).expect("read");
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
fn an_edit_after_the_last_turn_is_named() {
    let mut session = Session::new();
    for name in ["agents.txt", "deleted.txt", "again.txt"] {
        session.write(name, "old\n");
    }
    session.checkpoint(0);
    for name in ["agents.txt", "deleted.txt", "again.txt", "old.txt"] {
        session.write(name, "agent\n");
    }
    session.ends(10);
    session.write("again.txt", "person\n");
    // Nothing is lost when a file that somebody deleted comes back.
    std::fs::remove_file(session.dir().join("deleted.txt")).expect("gone");
    let checkpoints = checkpoint_prefix("t");
    let names = git::refs(session.dir(), &checkpoints).expect("checkpoints");
    let steps = git::revert_steps(session.dir(), &format!("{checkpoints}{:010}", 0)).expect("steps");
    assert_eq!(steps.len(), 4);
    assert_eq!(
        lose_edits(session.dir(), &names, &steps),
        Ok(vec!["again.txt".to_owned()])
    );
}
