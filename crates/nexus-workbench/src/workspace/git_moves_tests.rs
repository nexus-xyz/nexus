use super::*;

/// `main` with one commit, its remote, and a worktree beside it on `fix`.
struct Repos {
    root: tempfile::TempDir,
}

impl Repos {
    fn new() -> Repos {
        let repos = Repos {
            root: tempfile::tempdir().expect("a folder"),
        };
        for folder in ["remote", "main"] {
            std::fs::create_dir(repos.at(folder)).expect("made");
        }
        repos.git("remote", &["init", "--quiet", "--bare"]);
        repos.git("main", &["init", "--quiet", "--initial-branch=main"]);
        for (name, value) in [
            ("user.name", "T"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            repos.git("main", &["config", name, value]);
        }
        repos.commit("main");
        repos.git("main", &["remote", "add", "origin", "../remote"]);
        repos.git("main", &["worktree", "add", "--quiet", "-b", "fix", "../fix"]);
        repos
    }

    fn at(&self, folder: &str) -> PathBuf {
        self.root.path().join(folder)
    }

    fn git(&self, folder: &str, args: &[&str]) {
        git::git(&self.at(folder), args).unwrap_or_else(|error| panic!("git {args:?}: {error}"));
    }

    /// No file changes.
    fn commit(&self, folder: &str) {
        self.git(folder, &["commit", "--quiet", "--allow-empty", "-m", "More"]);
    }
}

/// A look at a session's own worktree, made from `main`.
fn own(moves: &mut GitMoves, dir: &Path) -> bool {
    moves.moved(dir, || Some("main".to_owned()))
}

#[test]
fn a_look_runs_no_git_until_gits_files_change() {
    let repos = Repos::new();
    for folder in ["main", "fix"] {
        let mut moves = GitMoves::default();
        assert!(moves.moved(&repos.at(folder), || None), "the first look");
        moves.fresh = false;
        std::fs::write(repos.at(folder).join("a.txt"), "a\n").expect("written");
        assert!(!moves.moved(&repos.at(folder), || panic!("it asked git")));
        repos.git(folder, &["add", "a.txt"]);
        assert!(!moves.moved(&repos.at(folder), || panic!("it asked git")));
    }
}

#[test]
fn a_change_right_before_a_look_is_looked_at_again() {
    let repos = Repos::new();
    let mut moves = GitMoves::default();
    moves.moved(&repos.at("main"), || None);
    assert!(moves.fresh);
    let mut asked = false;
    let moved = moves.moved(&repos.at("main"), || {
        asked = true;
        None
    });
    assert!(asked && !moved);
}

/// All of these change no file of the folder.
#[test]
fn a_shells_git_moves_a_worktree_and_its_main_folder() {
    let repos = Repos::new();
    for folder in ["main", "fix"] {
        let mut moves = GitMoves::default();
        let mut look = || moves.moved(&repos.at(folder), || None);
        assert!(look());
        let mut after = |args: &[&str]| {
            repos.git(folder, args);
            assert!(look(), "{folder}: git {args:?}");
            assert!(!look(), "{folder}: git {args:?}, once");
        };
        let branch = format!("{folder}-2");
        after(&["commit", "--quiet", "--allow-empty", "-m", "One"]);
        after(&["push", "--quiet", "--set-upstream", "origin", "HEAD"]);
        after(&["commit", "--quiet", "--allow-empty", "-m", "Two"]);
        after(&["push", "--quiet"]);
        after(&["reset", "--quiet", "--soft", "HEAD~1"]);
        after(&["switch", "--quiet", "-c", &branch]);
    }
}

#[test]
fn packed_branches_are_the_same_branches() {
    let repos = Repos::new();
    let mut moves = GitMoves::default();
    assert!(moves.moved(&repos.at("main"), || None));
    repos.git("main", &["pack-refs", "--all", "--prune"]);
    assert!(!moves.moved(&repos.at("main"), || None));
    repos.commit("main");
    assert!(moves.moved(&repos.at("main"), || None));
}

#[test]
fn another_sessions_branch_moves_nothing_and_the_base_does() {
    let repos = Repos::new();
    repos.git("main", &["config", "branch.fix.gh-merge-base", "main"]);
    repos.git("main", &["worktree", "add", "--quiet", "-b", "other", "../other"]);
    let fix = repos.at("fix");
    let mut moves = GitMoves::default();
    assert!(own(&mut moves, &fix));
    repos.commit("other");
    repos.git("main", &["branch", "third"]);
    assert!(!own(&mut moves, &fix));
    repos.commit("main");
    assert!(own(&mut moves, &fix), "it is behind its base now");
}

#[test]
fn a_fetch_that_brings_commits_moves_it() {
    let repos = Repos::new();
    repos.git("main", &["push", "--quiet", "--set-upstream", "origin", "main"]);
    let there = repos.at("remote");
    let folder = repos.at("main");
    let mut moves = GitMoves::default();
    assert!(moves.moved(&folder, || None));
    repos.git("main", &["fetch", "--quiet"]);
    assert!(!moves.moved(&folder, || None));
    let name = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
    let tree = git::git(&there, &["rev-parse", "main^{tree}"]).expect("a tree");
    let more = [name.as_slice(), &["commit-tree", &tree, "-p", "main", "-m", "Theirs"]].concat();
    let more = git::git(&there, &more).expect("a commit");
    repos.git("remote", &["update-ref", "refs/heads/main", &more]);
    repos.git("main", &["fetch", "--quiet"]);
    assert!(moves.moved(&folder, || None), "its upstream is ahead now");
}

#[test]
fn a_folder_with_no_repository_says_what_moves_in_it() {
    let repos = Repos::new();
    let folder = repos.root.path();
    let mut moves = GitMoves::default();
    assert!(moves.moved(folder, || None));
    assert!(!moves.moved(folder, || None));
    repos.commit("fix");
    assert!(moves.moved(folder, || None), "a repository inside it");
    repos.git("", &["init", "--quiet"]);
    assert!(moves.moved(folder, || None), "it is one itself now");
}

/// Git can keep every branch in tables of its own instead of files.
#[test]
fn branches_in_tables_move_too() {
    let folder = tempfile::tempdir().expect("a folder");
    let run = |args: &[&str]| git::git(folder.path(), args);
    if run(&["init", "--quiet", "--ref-format=reftable"]).is_err() {
        // An older git has none.
        return;
    }
    let name = [
        "-c",
        "user.name=T",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let commit = [name.as_slice(), &["commit", "--quiet", "--allow-empty", "-m", "One"]].concat();
    run(&commit).expect("a commit");
    let mut moves = GitMoves::default();
    assert!(moves.moved(folder.path(), || None));
    moves.fresh = false;
    run(&commit).expect("a commit");
    assert!(moves.moved(folder.path(), || None));
}
