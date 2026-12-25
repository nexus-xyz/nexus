//! A session that works in a folder that another app made. Whatever ends the session, the folder, its branch and the
//! other app's saved points stay as they are. Only the saved points under the session's own id go with it.
use std::path::Path;

use super::archive::git;
use super::*;
use crate::ThreadPatch;
use crate::changes_source::checkpoint_prefix;
use crate::cleanup::Rules;
use crate::event::Worktree;

#[path = "borrowed/gone.rs"]
mod gone;

const THREAD: &str = "thread-borrowed";
/// The same session in the app that made the folder. Its id starts like ours, so a loose match would take its refs.
const THEIRS: &str = "thread-borrowed-theirs";
const BRANCH: &str = "theirs/work";

struct Borrowed {
    f: Fixture,
    repo: PathBuf,
    dir: PathBuf,
    before: String,
}

/// A folder with a commit on no remote, a changed file, a staged one and an untracked one, and a session that borrows
/// it. The folder is where Nexus keeps its own worktrees, so only the mark tells them apart.
fn borrowed() -> Borrowed {
    let f = Fixture::new();
    let repo = f.root.join("repo");
    let dir = f.root.join("trees").join("repo").join("theirs-work");
    std::fs::create_dir_all(&repo).expect("repo");
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    std::fs::write(repo.join("code.txt"), "base\n").expect("file");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "base"]);
    let path = dir.to_string_lossy().into_owned();
    git(&repo, &["worktree", "add", "--quiet", "-b", BRANCH, &path]);
    git(&dir, &["commit", "--quiet", "--allow-empty", "-m", "only here"]);
    std::fs::write(dir.join("code.txt"), "changed\n").expect("changed");
    std::fs::write(dir.join("staged.txt"), "staged\n").expect("staged");
    git(&dir, &["add", "staged.txt"]);
    std::fs::write(dir.join("draft.txt"), "untracked\n").expect("untracked");
    for id in [THREAD, THEIRS] {
        crate::git::checkpoint(&dir, &format!("{}{:010}", checkpoint_prefix(id), 1)).expect("saved point");
    }

    f.wb.set_worktree_roots(Some(f.root.join("trees")), None);
    let mut record = super::record(THREAD, &f.backend.identity.scope);
    record.summary.project_id = f.wb.add_project(&repo).expect("project").id;
    record.summary.worktree = Some(Worktree {
        path,
        branch: BRANCH.into(),
        base: "main".into(),
        removed: false,
        borrowed: true,
        pull_request: None,
        pull_requests: Vec::new(),
        created_pull_requests: Vec::new(),
        review: None,
        changes: None,
    });
    f.wb.store().insert_thread(&record).expect("thread");
    f.wb.register_session_sync(THREAD, Some(&f.backend.identity));
    let before = state(&repo, &dir);
    assert_eq!(own_points(&repo), 1);
    Borrowed { f, repo, dir, before }
}

/// The folder's files, what git says of them, the worktrees, and every ref but the session's own saved points.
fn state(repo: &Path, dir: &Path) -> String {
    let refs = git(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let refs: Vec<&str> = refs
        .lines()
        .filter(|name| !name.starts_with(&checkpoint_prefix(THREAD)))
        .collect();
    assert_eq!(refs.len(), 3, "main, their branch and their saved point: {refs:?}");
    let files = ["code.txt", "staged.txt", "draft.txt"]
        .map(|name| std::fs::read_to_string(dir.join(name)).unwrap_or_else(|error| format!("{name}: {error}")));
    [
        refs.join("\n"),
        git(repo, &["worktree", "list", "--porcelain"]),
        git(dir, &["status", "--porcelain", "--branch"]),
        files.concat(),
    ]
    .join("\n")
}

fn own_points(repo: &Path) -> usize {
    let refs = git(repo, &["for-each-ref", "--format=%(refname)"]);
    refs.lines()
        .filter(|name| name.starts_with(&checkpoint_prefix(THREAD)))
        .count()
}

impl Borrowed {
    fn archive(&self) {
        let archived = ThreadPatch {
            archived: Some(true),
            ..Default::default()
        };
        self.f.wb.update(THREAD, archived).expect("archive");
    }

    /// The session is over, and took only its own saved points.
    fn ended_alone(&self) {
        assert!(!self.f.wb.has_thread(THREAD));
        assert_eq!(state(&self.repo, &self.dir), self.before);
        assert_eq!(own_points(&self.repo), 0, "its own saved points go");
    }
}

#[tokio::test]
async fn delete_leaves_a_borrowed_folder_and_asks_nothing() {
    let b = borrowed();
    let left =
        b.f.wb
            .delete_thread(THREAD)
            .await
            .expect("nothing is lost, so nothing refuses");
    assert_eq!(left, Vec::<String>::new(), "nothing to tell the person");
    b.ended_alone();
}

#[tokio::test]
async fn a_delete_that_discards_leaves_a_borrowed_folder() {
    let b = borrowed();
    let left = b.f.wb.delete_thread_with_options(THREAD, true).await.expect("deleted");
    assert_eq!(left, Vec::<String>::new());
    b.ended_alone();
}

#[tokio::test]
async fn a_delete_on_another_computer_commits_nothing_in_a_borrowed_folder() {
    let b = borrowed();
    let sync_id = b.f.target(THREAD).sync_id;
    *b.f.backend.archives.lock().expect("archives") = Some(HashMap::new());
    b.f.backend.server.lock().expect("server").deleted.push(sync_id);
    assert_eq!(b.f.wb.sync_archives_once().await, 1);
    b.ended_alone();
}

#[tokio::test]
async fn archive_and_clean_up_leave_a_borrowed_folder() {
    let b = borrowed();
    b.archive();
    // Archive drops the session's own saved points on a thread of its own.
    let gone = async {
        while own_points(&b.repo) > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), gone)
        .await
        .expect("its own saved points go");
    assert_eq!(state(&b.repo, &b.dir), b.before);

    let rules = Rules {
        archived: true,
        merged: true,
        idle_days: Some(1),
    };
    // Even a merged pull request at the folder's own commit does not make it ours.
    let head = git(&b.dir, &["rev-parse", "HEAD"]);
    let year = crate::now_ms() + 365 * 24 * 60 * 60 * 1000;
    let merged = Arc::new(move |_: &ThreadSummary, _: &Path| Some(head.clone()));
    let report = b.f.wb.clean_worktrees_as_of(&rules, merged, year).await.expect("swept");
    assert!(report.removed.is_empty() && report.kept.is_empty(), "{report:?}");
    assert_eq!(state(&b.repo, &b.dir), b.before);
}

#[tokio::test]
async fn nobody_can_remove_a_borrowed_folder_from_a_list() {
    let b = borrowed();
    let refused = b.f.wb.remove_worktree(THREAD).await.expect_err("it is not ours");
    assert!(refused.contains("Another app made"), "{refused}");
    // Neither the session's nor one that no session names.
    assert_eq!(b.f.wb.worktrees().expect("worktrees"), Vec::new());
    let path = b.dir.to_string_lossy();
    b.f.wb.remove_orphan_worktree(&path).await.expect_err("no orphan");
    assert_eq!(state(&b.repo, &b.dir), b.before);
    assert_eq!(own_points(&b.repo), 1, "the session goes on, with its saved points");
}

/// The engine reads the session as at home in the folder, also after a restart.
#[tokio::test]
async fn a_borrowed_folder_is_where_the_session_works() {
    let b = borrowed();
    let wb = b.f.reopen();
    let record = wb.record(THREAD).expect("thread");
    let worktree = record.summary.worktree.clone().expect("a worktree");
    assert!(worktree.borrowed && !worktree.removed);
    assert_eq!(wb.workdir(&record), Some(b.dir.clone()));
}

/// The app that made the folder can remove it. The session says so, can still be read, and nothing makes the folder.
#[tokio::test]
async fn a_borrowed_folder_that_is_gone_is_said_and_never_made_again() {
    let b = borrowed();
    b.f.event(THREAD, "from before");
    std::fs::remove_dir_all(&b.dir).expect("the other app removes it");
    let listed = git(&b.repo, &["worktree", "list", "--porcelain"]);
    let events = b.f.wb.events(THREAD, 0).expect("readable").len();

    let reason = format!(
        "Another app made this session's folder, and {} is not there any more",
        b.dir.display()
    );
    let refused = b.f.wb.send(THREAD, "go on").await.expect_err("no folder to run in");
    assert_eq!(refused, format!("{reason}, so it can't run any more."));
    let refused =
        b.f.wb
            .revert_to_turn(THREAD, 1)
            .await
            .expect_err("no folder to restore");
    assert!(refused.starts_with(&reason), "{refused}");
    assert_eq!(
        b.f.wb.events(THREAD, 0).expect("readable").len(),
        events,
        "no message nobody read"
    );
    assert!(!b.dir.exists());

    b.f.wb.delete_thread(THREAD).await.expect("deleted");
    assert_eq!(own_points(&b.repo), 0);
    assert!(!b.dir.exists());
    assert_eq!(
        git(&b.repo, &["worktree", "list", "--porcelain"]),
        listed,
        "git still knows it"
    );
}

/// A session of ours whose own folder is gone takes only its own entry out of git.
#[tokio::test]
async fn another_sessions_delete_leaves_the_git_entry_of_a_borrowed_folder_that_is_gone() {
    for discard in [false, true] {
        let b = borrowed();
        let ours = b.f.root.join("trees").join("repo").join("ours");
        let path = ours.to_string_lossy().into_owned();
        git(&b.repo, &["worktree", "add", "--quiet", "-b", "nexus/ours", &path]);
        let mut record = b.f.wb.record(THREAD).expect("thread");
        record.summary.id = "ours".into();
        let worktree = record.summary.worktree.as_mut().expect("a worktree");
        (worktree.path, worktree.branch, worktree.borrowed) = (path, "nexus/ours".into(), false);
        b.f.wb.store().insert_thread(&record).expect("thread");
        std::fs::remove_dir_all(&b.dir).expect("theirs goes");
        std::fs::remove_dir_all(&ours).expect("ours goes");

        b.f.wb
            .delete_thread_with_options("ours", discard)
            .await
            .expect("deleted");
        let listed = git(&b.repo, &["worktree", "list", "--porcelain"]);
        let branch = |name: &str| listed.contains(&format!("branch refs/heads/{name}"));
        assert!(branch(BRANCH), "theirs stays, discard {discard}: {listed}");
        assert!(!branch("nexus/ours"), "ours goes, discard {discard}: {listed}");
    }
}

/// Once the other app is gone, an app takes the mark off, and the session is as any of ours: also in a folder that is
/// not where Nexus keeps its worktrees.
#[tokio::test]
async fn without_the_mark_the_folder_is_the_sessions_own() {
    let b = borrowed();
    b.f.wb.set_worktree_roots(Some(b.f.root.join("elsewhere")), None);
    b.f.wb
        .change(THREAD, |record| {
            record.summary.worktree.as_mut().expect("a worktree").borrowed = false;
        })
        .expect("saved");
    let wb = b.f.reopen();
    let listed = wb.worktrees().expect("worktrees");
    let listed: Vec<_> = listed.iter().map(|tree| tree.thread_id.as_deref()).collect();
    assert_eq!(listed, [Some(THREAD)], "Settings lists it");

    let uncommitted = crate::git::WORKTREE_UNCOMMITTED;
    assert_eq!(
        wb.remove_worktree(THREAD).await.expect_err("work would be lost"),
        uncommitted
    );
    assert_eq!(wb.delete_thread(THREAD).await.expect_err("it asks first"), uncommitted);
    assert_eq!(state(&b.repo, &b.dir), b.before);

    let left = wb
        .delete_thread_with_options(THREAD, true)
        .await
        .expect("the person said yes");
    assert_eq!(left, Vec::<String>::new());
    assert!(!b.dir.exists(), "the folder goes");
    assert_eq!(own_points(&b.repo), 0);
    let theirs = git(
        &b.repo,
        &["for-each-ref", "--format=%(refname)", &checkpoint_prefix(THEIRS)],
    );
    assert_eq!(
        theirs.lines().count(),
        1,
        "nobody drops the saved points of the other id"
    );
}
