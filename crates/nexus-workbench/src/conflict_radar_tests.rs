use std::path::Path;

use super::*;
use crate::git::git;

const ORIGINAL: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";

/// What one session does to the repository.
#[derive(Debug, Clone, Copy)]
enum Change {
    Nothing,
    FirstLine,
    LastLine,
    /// The first line again, in other words than `FirstLine`.
    FirstLineOtherwise,
    Delete,
    Rename,
    NewFile,
    NewFileOtherwise,
}

const CHANGES: [Change; 8] = [
    Change::Nothing,
    Change::FirstLine,
    Change::LastLine,
    Change::FirstLineOtherwise,
    Change::Delete,
    Change::Rename,
    Change::NewFile,
    Change::NewFileOtherwise,
];

fn run(dir: &Path, args: &[&str]) -> String {
    git(dir, args).unwrap_or_else(|error| panic!("git {args:?}: {error}"))
}

fn commit(dir: &Path, message: &str) {
    run(dir, &["add", "-A"]);
    run(dir, &["commit", "-q", "--allow-empty", "-m", message]);
}

fn repository_in(root: &Path) -> PathBuf {
    let dir = root.join("repo");
    std::fs::create_dir(&dir).expect("folder");
    run(&dir, &["init", "-q", "-b", "main"]);
    run(&dir, &["config", "user.name", "t"]);
    run(&dir, &["config", "user.email", "t@example.com"]);
    run(&dir, &["config", "commit.gpgsign", "false"]);
    run(&dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("a.txt"), ORIGINAL).expect("write");
    commit(&dir, "start");
    dir
}

/// A session in a worktree of its own, with `change` committed.
fn session(repo: &Path, name: &str, change: Change) -> Candidate {
    let dir = repo.parent().expect("parent").join(name);
    run(
        repo,
        &["worktree", "add", "-q", "-b", name, dir.to_str().expect("path"), "main"],
    );
    let file = dir.join("a.txt");
    let write = |path: &Path, text: String| std::fs::write(path, text).expect("write");
    match change {
        Change::Nothing => {}
        Change::FirstLine => write(&file, ORIGINAL.replace("one", "uno")),
        Change::LastLine => write(&file, ORIGINAL.replace("nine", "nueve")),
        Change::FirstLineOtherwise => write(&file, ORIGINAL.replace("one", "um")),
        Change::Delete => std::fs::remove_file(&file).expect("remove"),
        Change::Rename => std::fs::rename(&file, dir.join("b.txt")).expect("rename"),
        Change::NewFile => write(&dir.join("new.txt"), "here\n".into()),
        Change::NewFileOtherwise => write(&dir.join("new.txt"), "there\n".into()),
    }
    commit(&dir, name);
    Candidate {
        session: name.into(),
        dir,
        branch: name.into(),
        attempt_of: None,
    }
}

/// What a real merge of `second` into `first` stops on, in a throwaway worktree.
fn real_merge(repo: &Path, first: &str, second: &str) -> bool {
    let dir = repo.parent().expect("parent").join("merge");
    let path = dir.to_str().expect("path");
    run(repo, &["worktree", "add", "-q", "--detach", path, first]);
    let conflicted = git(&dir, &["merge", "--no-ff", "--no-edit", second]).is_err();
    run(repo, &["worktree", "remove", "--force", path]);
    conflicted
}

/// For every two changes, the radar warns exactly when a real merge stops.
#[test]
fn the_radar_agrees_with_a_real_merge_for_every_two_changes() {
    let root = tempfile::tempdir().expect("folder");
    let repo = repository_in(root.path());
    let sessions: Vec<Candidate> = CHANGES
        .iter()
        .flat_map(|&change| ["x", "y"].map(|side| session(&repo, &format!("{side}-{change:?}"), change)))
        .collect();
    let (mut conflicts, mut clean) = (0, 0);
    for first in sessions.iter().step_by(2) {
        for second in sessions.iter().skip(1).step_by(2) {
            let radar = !scan(&[first.clone(), second.clone()]).is_empty();
            let real = real_merge(&repo, &first.branch, &second.branch);
            assert_eq!(radar, real, "{} then {}", first.branch, second.branch);
            if real { conflicts += 1 } else { clean += 1 }
        }
    }
    println!("{conflicts} pairs conflict, {clean} merge by themselves");
    assert!(conflicts > 0 && clean > 0, "both answers were tried");
}

#[test]
fn a_clash_names_both_sessions_and_the_file_and_changes_nothing() {
    let root = tempfile::tempdir().expect("folder");
    let repo = repository_in(root.path());
    let login = session(&repo, "login", Change::FirstLine);
    let pay = session(&repo, "pay", Change::FirstLineOtherwise);
    let docs = session(&repo, "docs", Change::NewFile);
    let before = run(&repo, &["for-each-ref"]);
    assert_eq!(
        scan(&[login.clone(), pay.clone(), docs]),
        [Clash {
            first: "login".into(),
            second: "pay".into(),
            files: vec!["a.txt".into()],
        }]
    );
    assert_eq!(run(&repo, &["for-each-ref"]), before, "no branch moved");
    for dir in [&login.dir, &pay.dir] {
        assert_eq!(run(dir, &["status", "--porcelain"]), "", "no file changed");
    }
}

#[test]
fn sessions_of_two_repositories_or_without_their_folder_never_clash() {
    let (one, two) = (
        tempfile::tempdir().expect("folder"),
        tempfile::tempdir().expect("folder"),
    );
    let here = session(&repository_in(one.path()), "login", Change::FirstLine);
    let there = session(&repository_in(two.path()), "pay", Change::FirstLineOtherwise);
    let gone = Candidate {
        session: "gone".into(),
        dir: one.path().join("nowhere"),
        branch: "gone".into(),
        attempt_of: None,
    };
    assert_eq!(scan(&[here, there, gone]), []);
}

/// Work the agent has not committed counts, and reading it leaves the session as it was: the same files, the same
/// index, the same commits and no new ref.
#[test]
fn work_that_is_not_committed_clashes_and_is_left_as_it_was() {
    let root = tempfile::tempdir().expect("folder");
    let repo = repository_in(root.path());
    let login = session(&repo, "login", Change::Nothing);
    let pay = session(&repo, "pay", Change::Nothing);
    let docs = session(&repo, "docs", Change::Nothing);
    // One file is changed, one is changed and staged, and one is new in two sessions.
    std::fs::write(login.dir.join("a.txt"), ORIGINAL.replace("one", "uno")).expect("write");
    std::fs::write(pay.dir.join("a.txt"), ORIGINAL.replace("one", "um")).expect("write");
    run(&pay.dir, &["add", "a.txt"]);
    std::fs::write(login.dir.join("new.txt"), "here\n").expect("write");
    std::fs::write(docs.dir.join("new.txt"), "there\n").expect("write");

    let state = |dir: &Path| {
        (
            run(dir, &["status", "--porcelain"]),
            run(dir, &["diff", "--cached"]),
            run(dir, &["diff"]),
            run(dir, &["rev-parse", "HEAD"]),
            run(dir, &["for-each-ref"]),
            run(dir, &["stash", "list"]),
        )
    };
    let before: Vec<_> = [&login, &pay, &docs].map(|one| state(&one.dir)).into();
    let clashes = scan(&[login.clone(), pay.clone(), docs.clone()]);
    let after: Vec<_> = [&login, &pay, &docs].map(|one| state(&one.dir)).into();

    assert_eq!(
        clashes,
        [
            Clash {
                first: "login".into(),
                second: "pay".into(),
                files: vec!["a.txt".into()],
            },
            Clash {
                first: "login".into(),
                second: "docs".into(),
                files: vec!["new.txt".into()],
            },
        ]
    );
    assert_eq!(after, before);
}

#[test]
fn attempts_at_one_task_are_not_compared_and_other_tasks_are() {
    let root = tempfile::tempdir().expect("folder");
    let repo = repository_in(root.path());
    let attempt = |name: &str, change, task: Option<&str>| Candidate {
        attempt_of: task.map(String::from),
        ..session(&repo, name, change)
    };
    let one = attempt("one", Change::FirstLine, Some("fix"));
    let two = attempt("two", Change::FirstLineOtherwise, Some("fix"));
    assert_eq!(scan(&[one.clone(), two.clone()]), []);
    let other = attempt("other", Change::Delete, Some("tidy"));
    let pairs: Vec<_> = scan(&[one, two, other])
        .into_iter()
        .map(|clash| (clash.first, clash.second))
        .collect();
    assert_eq!(pairs, [("one".into(), "other".into()), ("two".into(), "other".into())]);
}
