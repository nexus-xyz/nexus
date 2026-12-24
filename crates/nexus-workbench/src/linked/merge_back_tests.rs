//! Which branch a session's own goes back into, on a scratch repository.

use super::*;

const BRANCH: &str = "nexus/fix-a1b2";

fn repository() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let run = |args: &[&str]| git::git(folder.path(), args).unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    run(&["init", "-q", "-b", "main"]);
    run(&["config", "user.name", "T"]);
    run(&["config", "user.email", "t@example.com"]);
    run(&["config", "commit.gpgsign", "false"]);
    run(&["commit", "-q", "--allow-empty", "-m", "base"]);
    run(&["branch", "feature/x"]);
    run(&["branch", BRANCH]);
    folder
}

#[test]
fn the_branch_it_was_made_from_is_a_local_one() {
    let folder = repository();
    let from = |recorded: &str| made_from(folder.path(), BRANCH, recorded);
    assert_eq!(from("main").as_deref(), Ok("main"));
    assert_eq!(from("feature/x").as_deref(), Ok("feature/x"));
    // `origin` is a remote only once the repository has it.
    assert!(from("origin/main").is_err());
    git::git(folder.path(), &["remote", "add", "origin", "https://example.com/a.git"])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(from("origin/main").as_deref(), Ok("main"));
    assert!(from("origin/gone").is_err_and(|error| error.contains("not a local branch")));
    let head = git::git(folder.path(), &["rev-parse", "HEAD"]).unwrap_or_default();
    assert!(from(&head).is_err_and(|error| error.contains("made from a commit")));
}

#[test]
fn a_folder_that_left_the_sessions_branch_is_refused() {
    let folder = repository();
    let target = Target {
        dir: folder.path().into(),
        branch: BRANCH.into(),
        child_dir: Some(folder.path().into()),
        title: "Fix".into(),
        folder: "The project's folder",
        onto: None,
        message: "Merge".into(),
    };
    let checked = |args: &[&str]| {
        git::git(folder.path(), args).unwrap_or_else(|e| panic!("{e}"));
        on_its_own_branch(&target)
    };
    assert!(checked(&["checkout", "-q", "main"]).is_err_and(|error| error.contains("has main checked out")));
    assert!(checked(&["checkout", "-q", "--detach"]).is_err_and(|error| error.contains("detached HEAD")));
    assert_eq!(checked(&["checkout", "-q", BRANCH]), Ok(()));
}
