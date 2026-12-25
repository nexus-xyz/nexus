//! What a commit of some files takes, in real repositories.

use std::path::PathBuf;

use super::*;

const ME: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "Ada"),
    ("GIT_AUTHOR_EMAIL", "ada@example.com"),
    ("GIT_COMMITTER_NAME", "Ada"),
    ("GIT_COMMITTER_EMAIL", "ada@example.com"),
];

struct Folder(PathBuf);

impl Folder {
    /// A repository with one commit of `files`, or with none.
    fn new(files: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!("nexus-commit-files-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let folder = Folder(dir);
        folder.git(&["init", "-q"]);
        for file in files {
            folder.write(file, &format!("{file}, line 1\nline 2\nline 3\nline 4\n"));
        }
        if !files.is_empty() {
            folder.git(&["add", "--all"]);
            git_with(&folder.0, &["commit", "-q", "-m", "Start"], &ME).expect("a commit");
        }
        folder
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args).unwrap_or_else(|error| panic!("{args:?}: {error}"))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("written");
    }

    fn commit(&self, files: &[&str]) -> Result<(), String> {
        let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
        commit(&self.0, "Some of it", &files, &ME)
    }

    /// The last commit's files, as `M path`.
    fn last(&self) -> Vec<String> {
        let listed = self.git(&["show", "--no-renames", "--name-status", "--format=", "HEAD"]);
        listed.lines().map(|line| line.replace('\t', " ")).collect()
    }

    fn status(&self) -> Vec<String> {
        let args = ["status", "--porcelain", "--no-renames", "--untracked-files=all", "-z"];
        self.git(&args)
            .split('\0')
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn takes_only_the_files_and_keeps_what_is_staged_of_others() {
    let folder = Folder::new(&["mine.txt", "staged.txt", "both.txt", "gone.txt"]);
    folder.write("mine.txt", "mine\n");
    folder.write("new file.txt", "new\n");
    std::fs::remove_file(folder.0.join("gone.txt")).expect("removed");
    // The person staged one file, and a first part of another.
    folder.write("staged.txt", "staged\n");
    folder.write("both.txt", "first\n");
    folder.git(&["add", "staged.txt", "both.txt"]);
    folder.write("both.txt", "first and second\n");
    folder.write("other.txt", "not the agent's\n");

    folder
        .commit(&["mine.txt", "new file.txt", "gone.txt"])
        .expect("a commit");
    assert_eq!(folder.last(), ["D gone.txt", "M mine.txt", "A new file.txt"]);
    assert_eq!(folder.status(), ["MM both.txt", "M  staged.txt", "?? other.txt"]);
    assert_eq!(folder.git(&["show", ":both.txt"]), "first");
}

#[test]
fn takes_a_file_whole_when_a_part_of_it_was_staged() {
    let folder = Folder::new(&["a.txt"]);
    folder.write("a.txt", "first\n");
    folder.git(&["add", "a.txt"]);
    folder.write("a.txt", "first\nsecond\n");
    folder.commit(&["a.txt"]).expect("a commit");
    assert_eq!(folder.git(&["show", "HEAD:a.txt"]), "first\nsecond");
    assert!(folder.status().is_empty());
}

#[test]
fn a_renamed_file_leaves_its_old_place() {
    for staged in [false, true] {
        for named in ["new.txt", "old.txt"] {
            let folder = Folder::new(&["old.txt", "other.txt"]);
            std::fs::rename(folder.0.join("old.txt"), folder.0.join("new.txt")).expect("renamed");
            folder.write("other.txt", "changed\n");
            if staged {
                folder.git(&["add", "old.txt", "new.txt"]);
            }
            folder.commit(&[named]).expect("a commit");
            assert_eq!(folder.last(), ["A new.txt", "D old.txt"], "{named}, staged: {staged}");
            assert_eq!(folder.status(), [" M other.txt"]);
        }
    }
}

#[test]
fn refuses_by_name_and_changes_nothing() {
    let folder = Folder::new(&["a.txt", "same.txt"]);
    folder.write("a.txt", "changed\n");
    folder.write("new.txt", "new\n");
    let before = folder.status();
    let refused = |files: &[&str]| folder.commit(files).expect_err("a refusal");
    assert_eq!(refused(&["a.txt", "same.txt"]), "No change to commit in same.txt.");
    assert_eq!(refused(&["new.txt", "none.txt"]), "No change to commit in none.txt.");
    assert_eq!(refused(&["a.txt", "../a.txt"]), "Not in this folder: ../a.txt.");
    assert_eq!(refused(&["/etc/hosts"]), "Not in this folder: /etc/hosts.");
    assert_eq!(refused(&[]), "Pick at least one file to commit.");
    // A name is no pattern.
    assert_eq!(refused(&["*.txt"]), "No change to commit in *.txt.");
    assert_eq!(folder.status(), before);
    assert_eq!(folder.git(&["rev-list", "--count", "HEAD"]), "1");
}

#[test]
fn a_commit_that_git_refuses_leaves_new_files_untracked() {
    let folder = Folder::new(&["a.txt"]);
    folder.write("new.txt", "new\n");
    folder.git(&["config", "core.hooksPath", "hooks"]);
    folder.git(&["config", "gpg.program", "nexus-has-no-such-program"]);
    folder.git(&["config", "commit.gpgSign", "true"]);
    folder.commit(&["new.txt"]).expect_err("nothing signs it");
    assert_eq!(folder.status(), ["?? new.txt"]);
}

#[test]
fn a_merge_that_is_not_finished_takes_every_change() {
    let folder = Folder::new(&["a.txt"]);
    folder.git(&["switch", "-q", "-c", "theirs"]);
    folder.write("b.txt", "theirs\n");
    folder.commit(&["b.txt"]).expect("a commit to merge");
    folder.git(&["switch", "-q", "-"]);
    folder.write("a.txt", "changed\n");
    folder.commit(&["a.txt"]).expect("a commit of our own");
    git_with(&folder.0, &["merge", "-q", "--no-commit", "theirs"], &ME).expect("a merge that waits");
    folder.write("a.txt", "changed again\n");
    let refused = folder.commit(&["a.txt"]).expect_err("git takes all of a merge");
    assert!(refused.starts_with("A merge is not finished here"), "{refused}");
}

#[test]
fn the_first_commit_takes_only_the_files() {
    let folder = Folder::new(&[]);
    folder.write("a.txt", "a\n");
    folder.write("b.txt", "b\n");
    folder.commit(&["a.txt"]).expect("a commit");
    assert_eq!(folder.last(), ["A a.txt"]);
    assert_eq!(folder.status(), ["?? b.txt"]);
}

#[test]
fn paths_are_of_the_folder_and_not_of_the_repository() {
    let folder = Folder::new(&["app/a.txt", "a.txt"]);
    folder.write("app/a.txt", "changed\n");
    folder.write("a.txt", "changed too\n");
    commit(&folder.0.join("app"), "Some of it", &["a.txt".to_owned()], &ME).expect("a commit");
    assert_eq!(folder.last(), ["M app/a.txt"]);
    assert_eq!(folder.status(), [" M a.txt"]);
}

#[test]
fn a_file_that_became_a_folder_goes_whole() {
    let folder = Folder::new(&["a", "b.txt"]);
    std::fs::remove_file(folder.0.join("a")).expect("removed");
    folder.write("a/one.txt", "one\n");
    folder.write("b.txt", "changed\n");
    folder.commit(&["a/one.txt"]).expect("a commit");
    assert_eq!(folder.last(), ["D a", "A a/one.txt"]);
    assert_eq!(folder.status(), [" M b.txt"]);
}

#[test]
fn a_folder_that_became_a_file_goes_whole() {
    let folder = Folder::new(&["x/one.txt", "x/two.txt", "b.txt"]);
    std::fs::remove_dir_all(folder.0.join("x")).expect("removed");
    folder.write("x", "a file now\n");
    folder.write("b.txt", "changed\n");
    folder.git(&["add", "b.txt"]);
    folder.commit(&["x"]).expect("a commit");
    assert_eq!(folder.last(), ["A x", "D x/one.txt", "D x/two.txt"]);
    assert_eq!(folder.status(), ["M  b.txt"], "what is staged stays staged");
}

#[test]
fn a_file_goes_when_an_empty_folder_has_its_name() {
    let folder = Folder::new(&["a", "b.txt"]);
    std::fs::remove_file(folder.0.join("a")).expect("removed");
    std::fs::create_dir(folder.0.join("a")).expect("a folder");
    folder.commit(&["a"]).expect("a commit");
    assert_eq!(folder.last(), ["D a"]);
    assert_eq!(folder.status(), [""; 0]);
}

#[cfg(unix)]
#[test]
fn a_folder_that_became_a_link_goes_whole() {
    let folder = Folder::new(&["x/one.txt", "there/one.txt"]);
    std::fs::remove_dir_all(folder.0.join("x")).expect("removed");
    std::os::unix::fs::symlink("there", folder.0.join("x")).expect("a link");
    folder.commit(&["x"]).expect("a commit");
    assert_eq!(folder.last(), ["A x", "D x/one.txt"]);
    assert_eq!(folder.status(), [""; 0]);
}

/// A hook refuses the commit, so the index is as the person left it.
#[cfg(unix)]
#[test]
fn a_refused_commit_leaves_a_swapped_file_and_folder_as_they_were() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new(&["a", "x/one.txt", "b.txt"]);
    let hook = folder.0.join(".git/hooks/pre-commit");
    folder.write(".git/hooks/pre-commit", "#!/bin/sh\nexit 1\n");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("a hook");
    std::fs::remove_file(folder.0.join("a")).expect("removed");
    std::fs::remove_dir_all(folder.0.join("x")).expect("removed");
    folder.write("a/one.txt", "one\n");
    folder.write("x", "a file now\n");
    folder.write("b.txt", "changed\n");
    folder.git(&["add", "b.txt"]);
    let staged = || folder.git(&["ls-files", "--stage"]);
    let before = (staged(), folder.status());
    for files in [&["a/one.txt"][..], &["x"], &["a/one.txt", "x"]] {
        folder.commit(files).expect_err("the hook refuses");
        assert_eq!((staged(), folder.status()), before, "{files:?}");
    }
}

#[test]
fn takes_more_files_than_a_command_line_carries() {
    let folder = Folder::new(&["a.txt"]);
    let names: Vec<String> = (0..600).map(|n| format!("{n:03}-{}.txt", "x".repeat(60))).collect();
    for name in &names {
        folder.write(name, "new\n");
    }
    folder.write("a.txt", "changed\n");
    commit(&folder.0, "Some of it", &names, &ME).expect("a commit");
    assert_eq!(folder.last().len(), names.len());
    assert_eq!(folder.status(), [" M a.txt"]);
}

#[test]
fn a_draft_reads_only_the_files() {
    let folder = Folder::new(&["a.txt", "b.txt"]);
    folder.write("a.txt", "mine\n");
    folder.write("b.txt", "theirs\n");
    folder.write("new.txt", "new\n");
    folder.write("other.txt", "other\n");
    let files = ["a.txt".to_owned(), "new.txt".to_owned()];
    let (diff, cut, untracked) = patch(&folder.0, &files, 10_000).expect("a patch");
    assert!(diff.contains("+mine") && !diff.contains("theirs"), "{diff}");
    assert_eq!((cut, untracked), (false, vec!["new.txt".to_owned()]));
}

#[test]
fn a_pull_request_publishes_no_file_that_stays_out() {
    let folder = Folder::new(&["a.txt", "b.txt"]);
    folder.git(&["config", "user.name", "Ada"]);
    folder.git(&["config", "user.email", "ada@example.com"]);
    folder.write("a.txt", "the agent's\n");
    folder.write("mine.txt", "a person's note\n");
    let send = |files: Option<&[String]>| commit_before_push(&folder.0, "Fix it", files, false).expect("sent");
    // All of the view is committed already.
    send(Some(&[]));
    assert_eq!(folder.git(&["log", "--format=%s"]), "Start");
    send(Some(&["a.txt".to_owned()]));
    assert_eq!(folder.last(), ["M a.txt"]);
    assert_eq!(folder.status(), ["?? mine.txt"]);
    send(None);
    assert_eq!(folder.last(), ["A mine.txt"]);
}

#[test]
fn a_pull_requests_words_leave_out_what_stays_out() {
    let folder = Folder::new(&["a.txt", "b.txt", "gone.txt"]);
    let start = folder.git(&["rev-parse", "HEAD"]);
    folder.write("b.txt", "committed\n");
    folder.commit(&["b.txt"]).expect("a commit");
    folder.write("b.txt", "committed\nmy later edit\n");
    folder.write("a.txt", "the agent's\n");
    folder.write("new.txt", "new\n");
    folder.write("mine.txt", "a person's note\n");
    std::fs::remove_file(folder.0.join("gone.txt")).expect("removed");
    let before = folder.status();
    let read = |files: &[&str]| {
        let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
        branch_patch(&folder.0, &start, &files, 10_000).expect("a patch").0
    };
    let diff = read(&["a.txt", "new.txt", "gone.txt"]);
    for there in ["+the agent's", "+committed", "+new", "deleted file"] {
        assert!(diff.contains(there), "{there}: {diff}");
    }
    assert!(!diff.contains("note") && !diff.contains("my later edit"), "{diff}");
    folder.write("gone.txt/inside.txt", "in a folder\n");
    let diff = read(&["gone.txt/inside.txt"]);
    assert!(diff.contains("deleted file") && diff.contains("+in a folder"), "{diff}");
    std::fs::remove_dir_all(folder.0.join("gone.txt")).expect("removed");
    let diff = read(&[]);
    assert!(diff.contains("+committed") && !diff.contains("the agent's"), "{diff}");
    assert_eq!(folder.status(), before, "reading changes nothing");
}

/// An editor that saves a file as it was, or a build that writes it again, changes only its time.
#[test]
fn a_file_saved_again_as_it_was_has_no_change() {
    let folder = Folder::new(&["mine.txt", "same.txt"]);
    folder.write("mine.txt", "mine\n");
    let same = std::fs::File::options().write(true).open(folder.0.join("same.txt"));
    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    same.and_then(|file| file.set_modified(long_ago)).expect("another time");
    assert_eq!(
        folder.commit(&["mine.txt", "same.txt"]),
        Err("No change to commit in same.txt.".to_owned())
    );
    folder.commit(&["mine.txt"]).expect("a commit");
    assert_eq!(folder.last(), ["M mine.txt"]);
}
