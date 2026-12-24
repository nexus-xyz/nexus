use std::path::Path;

use super::*;

const THEN: &str = "refs/nexus/checkpoints/t/0000000001";

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Self {
        let folder = Folder(tempfile::tempdir().expect("a folder"));
        folder.git(&["init", "--quiet", "--initial-branch", "main"]);
        // The person's own settings must not change a byte of these files.
        folder.git(&["config", "core.autocrlf", "false"]);
        folder
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn git(&self, args: &[&str]) -> String {
        git::git(self.path(), args).expect("git")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("a file");
    }

    fn remove(&self, name: &str) {
        remove_if_there(&self.path().join(name)).expect("removed");
    }

    fn checkpoint(&self) {
        git::checkpoint(self.path(), THEN).expect("a checkpoint");
    }

    /// Every file and folder but git's own, with what each file says.
    fn all(&self) -> Vec<(String, String)> {
        let mut found = Vec::new();
        let mut folders = vec![self.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                let name = path.strip_prefix(self.path()).expect("inside").to_string_lossy();
                let name = name.replace('\\', "/");
                if name == ".git" {
                    continue;
                }
                if std::fs::symlink_metadata(&path).expect("there").is_dir() {
                    folders.push(path);
                    found.push((name, "folder".into()));
                } else {
                    let said = std::fs::read(&path).expect("a file");
                    found.push((name, String::from_utf8_lossy(&said).into_owned()));
                }
            }
        }
        found.sort();
        found
    }
}

fn plan(folder: &Folder) -> Result<Vec<RevertStep>, String> {
    git::revert_steps(folder.path(), &git::snapshot(folder.path())?, THEN)
}

fn back(folder: &Folder) -> Result<Swapped, NotBack> {
    let steps = plan(folder)?;
    swap(folder.path(), THEN, &steps)
}

/// A folder that changed in each way since its checkpoint: an edit, a new file, a deleted one, a file where a folder
/// was, a folder where a file was, and a repository that the agent cloned.
fn changed() -> Folder {
    let folder = Folder::new();
    folder.write("edited.txt", "then\n");
    folder.write("deleted/deep/a.txt", "then\n");
    folder.write("was-folder/a.txt", "then\n");
    folder.write("was-file", "then\n");
    folder.checkpoint();
    folder.write("edited.txt", "now\n");
    folder.write("new/b.txt", "now\n");
    folder.remove("deleted");
    folder.remove("was-folder");
    folder.write("was-folder", "now\n");
    folder.remove("was-file");
    folder.write("was-file/c.txt", "now\n");
    folder.write("cloned/d.txt", "now\n");
    let clone = folder.path().join("cloned");
    let run = |args: &[&str]| git::git(&clone, args).expect("git");
    run(&["init", "--quiet"]);
    run(&["add", "."]);
    run(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "--quiet",
        "-m",
        "one",
    ]);
    folder
}

#[test]
fn the_files_come_back_and_nothing_else_stays() {
    let folder = changed();
    let swapped = back(&folder).expect("back");
    swapped.keep();
    let files: Vec<_> = folder.all().into_iter().filter(|(_, said)| said != "folder").collect();
    let then = |name: &str| (name.to_owned(), "then\n".to_owned());
    assert_eq!(
        files,
        [
            then("deleted/deep/a.txt"),
            then("edited.txt"),
            then("was-file"),
            then("was-folder/a.txt"),
        ]
    );
}

#[test]
fn an_undo_leaves_every_file_as_it_was() {
    let folder = changed();
    let before = folder.all();
    let head = || git::git(&folder.path().join("cloned"), &["rev-parse", "HEAD"]);
    let commit = head().expect("a commit");
    let swapped = back(&folder).expect("back");
    assert_ne!(folder.all(), before);
    let undone = swapped.undo("The disk is full".into());
    assert_eq!(undone.left, Vec::<String>::new());
    assert!(
        undone.reason.starts_with("The disk is full. Nothing changed"),
        "{}",
        undone.reason
    );
    assert_eq!(folder.all(), before);
    assert_eq!(head().expect("a commit"), commit, "the clone keeps its history");
}

/// git fails after it wrote some of the files.
#[test]
fn a_failure_half_way_changes_nothing() {
    let folder = Folder::new();
    folder.write("a.txt", "then\n");
    folder.write("z.locked", "then\n");
    folder.checkpoint();
    folder.write("a.txt", "now\n");
    folder.write("z.locked", "now\n");
    folder.write("new.txt", "now\n");
    folder.write(".git/info/attributes", "*.locked filter=locked\n");
    for (key, value) in [("clean", "cat"), ("smudge", "false"), ("required", "true")] {
        folder.git(&["config", &format!("filter.locked.{key}"), value]);
    }
    let before = folder.all();
    let refused = back(&folder).expect_err("git cannot write one of them");
    assert!(
        refused.left.is_empty() && refused.reason.contains("Nothing changed"),
        "{refused:?}"
    );
    assert_eq!(folder.all(), before);
}

/// Something wrote a file while the others were back, so the undo cannot put that one in its place.
#[test]
fn an_undo_says_what_it_could_not_put_back() {
    let folder = Folder::new();
    folder.write("a.txt", "then\n");
    folder.checkpoint();
    folder.write("a.txt", "now\n");
    folder.write("new.txt", "the only copy\n");
    let swapped = back(&folder).expect("back");
    let aside = swapped.aside.clone();
    folder.write("new.txt", "written since\n");
    let undone = swapped.undo("No".into());
    assert_eq!(undone.left.len(), 1, "{undone:?}");
    assert!(
        undone.left[0].starts_with("new.txt") && undone.reason.contains(&undone.left[0]),
        "{undone:?}"
    );
    let read = |path: &Path| std::fs::read_to_string(path).expect("a file");
    assert_eq!(read(&folder.path().join("a.txt")), "now\n");
    assert_eq!(read(&folder.path().join("new.txt")), "written since\n");
    let held = std::fs::read_dir(&aside)
        .expect("what it holds")
        .map(|entry| read(&entry.expect("one").path()));
    assert!(held.collect::<Vec<_>>().contains(&"the only copy\n".to_owned()));
    // It waits there for the person, and no checkpoint and no commit takes it.
    assert!(!folder.git(&["status", "--porcelain"]).contains("going-back"));
}

/// A folder of the checkpoint is now a link to a place outside. Nothing there may change.
#[cfg(unix)]
#[test]
fn a_link_never_leads_out_of_the_folder() {
    let outside = tempfile::tempdir().expect("a folder");
    std::fs::write(outside.path().join("a.txt"), "outside\n").expect("a file");
    let folder = Folder::new();
    folder.write("inner/a.txt", "then\n");
    folder.checkpoint();
    folder.remove("inner");
    std::os::unix::fs::symlink(outside.path(), folder.path().join("inner")).expect("a link");
    let read = |path: &Path| std::fs::read_to_string(path.join("a.txt")).expect("a file");
    let link = || std::fs::read_link(folder.path().join("inner")).expect("the link");
    let swapped = back(&folder).expect("back");
    assert_eq!(read(&folder.path().join("inner")), "then\n");
    swapped.undo("No".into());
    assert_eq!(
        (read(outside.path()).as_str(), link().as_path()),
        ("outside\n", outside.path())
    );
    // git ignores the link, so nothing says whose it is.
    folder.write(".git/info/exclude", "inner\n");
    let refused = back(&folder).expect_err("the link is in the way");
    assert!(refused.left.is_empty(), "{refused:?}");
    assert_eq!(
        (read(outside.path()).as_str(), link().as_path()),
        ("outside\n", outside.path())
    );
}

/// Files that nothing shows as the agent's are where older ones must come back.
#[test]
fn a_file_in_the_way_stays_and_nothing_changes() {
    for (then, now) in [("a", "a/deep/mine.txt"), ("a/b.txt", "a")] {
        let folder = Folder::new();
        folder.write(then, "then\n");
        folder.write("edited.txt", "then\n");
        folder.checkpoint();
        folder.remove("a");
        folder.write(now, "mine\n");
        folder.write("edited.txt", "now\n");
        let before = folder.all();
        let mut steps = plan(&folder).expect("steps");
        steps.retain(|step| step.kept);
        let refused = swap(folder.path(), THEN, &steps).expect_err("it is in the way");
        assert!(
            refused.left.is_empty()
                && refused
                    .reason
                    .starts_with(&now.replace('/', std::path::MAIN_SEPARATOR_STR)),
            "{refused:?}"
        );
        assert_eq!(folder.all(), before, "{now}");
    }
}

#[test]
fn an_edit_after_the_last_turn_is_named() {
    let folder = Folder::new();
    let names = ["again.txt", "agents.txt", "deleted.txt"];
    for name in names {
        folder.write(name, "then\n");
    }
    folder.checkpoint();
    for name in names {
        folder.write(name, "agent\n");
    }
    let last = "refs/nexus/checkpoints/t/0000000010";
    git::checkpoint(folder.path(), last).expect("a checkpoint");
    folder.write("again.txt", "person\n");
    // A try that failed left a copy with that edit in it. It is not how the agent left the file.
    let copy = "refs/nexus/checkpoints/t/0000000010k1";
    git::checkpoint(folder.path(), copy).expect("a copy");
    // Nothing is lost when a file that somebody deleted comes back.
    folder.remove("deleted.txt");
    let steps = plan(&folder).expect("steps");
    assert_eq!(steps.len(), 3);
    let lost = lose_edits(folder.path(), &[THEN.into(), last.into(), copy.into()], &steps);
    assert_eq!(lost, Ok(vec!["again.txt".to_owned()]));
}
