//! `ownSessionWorktrees`: after an update replaced the app that made a session's folder, the folder becomes the
//! session's own. Everything here runs on a real repository.
use std::path::Path;

use nexus_protocol::own_worktrees::{OtherAppsPart, OwnSessionWorktreesAnswer, OwnSessionWorktreesArgs, SessionToOwn};

use super::archive::git;
use super::borrowed::{BRANCH, Borrowed, THEIRS, THREAD, borrowed, points, state};
use super::*;
use crate::cleanup::Rules;
use crate::owner::StoreOwner;
use crate::workspace::{Found, own_session_worktrees};

/// A second session of ours in the same folder.
const SECOND: &str = "t_00000000beef";

/// The data folder of the app that made the folder. It ran, and is closed now.
fn older_app(b: &Borrowed) -> PathBuf {
    let data = b.f.root.join("older-app");
    std::fs::create_dir_all(data.join("run")).expect("run");
    for lock in LOCKS {
        std::fs::write(data.join("run").join(lock), "1\n").expect("a lock file");
    }
    older_session(b, &data, THEIRS, &b.dir);
    data
}

const LOCKS: [&str; 2] = ["workbench.lock", "host.lock"];

/// A session of the older app, in the folder `dir` of the same project.
fn older_session(b: &Borrowed, data: &Path, id: &str, dir: &Path) {
    let store = Store::open(&data.join(crate::reader::STORE_FILE)).expect("the older store");
    let config = Config {
        scope: b.f.backend.identity.scope.clone(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let older = Workbench::new(store, b.f.host.clone(), config).expect("the older app");
    let mut record = b.f.wb.record(THREAD).expect("thread");
    record.summary.id = id.into();
    record.summary.project_id = older.add_project(&b.repo).expect("project").id;
    let worktree = record.summary.worktree.as_mut().expect("a worktree");
    (worktree.path, worktree.borrowed) = (dir.to_string_lossy().into_owned(), false);
    older.store().insert_thread(&record).expect("thread");
}

fn second_session(b: &Borrowed) {
    let mut record = b.f.wb.record(THREAD).expect("thread");
    record.summary.id = SECOND.into();
    b.f.wb.store().insert_thread(&record).expect("thread");
}

async fn own(wb: &Workbench, data: &Path, sessions: &[(&str, Option<&str>)]) -> Found<OwnSessionWorktreesAnswer> {
    let sessions = sessions.iter().map(|(session, was)| SessionToOwn {
        session: (*session).into(),
        was: was.map(str::to_owned),
    });
    let args = OwnSessionWorktreesArgs {
        other_data: data.to_string_lossy().into_owned(),
        sessions: sessions.collect(),
        idempotency_key: "k".into(),
    };
    own_session_worktrees(wb, args).await
}

fn borrows(wb: &Workbench, session: &str) -> bool {
    let record = wb.record(session).expect("thread");
    record.summary.worktree.expect("a worktree").borrowed
}

/// What stayed: the session, which part, and why.
fn left(answer: &OwnSessionWorktreesAnswer) -> Vec<(&str, &OtherAppsPart, &str)> {
    let left = answer.left.iter();
    left.map(|left| (left.session.as_str(), &left.what, left.reason.as_str()))
        .collect()
}

#[tokio::test]
async fn an_owned_folder_is_like_every_worktree_of_a_session() {
    let b = borrowed();
    // It is not where Nexus keeps its worktrees.
    b.f.wb.set_worktree_roots(Some(b.f.root.join("elsewhere")), None);
    let data = older_app(&b);
    let answer = own(&b.f.wb, &data, &[(THREAD, Some(THEIRS))]).await.expect("owned");
    assert_eq!((answer.owned.as_slice(), left(&answer)), (&[THREAD.into()][..], vec![]));
    assert_eq!(state(&b.repo, &b.dir), b.before, "the call itself touches nothing");
    assert_eq!((points(&b.repo, THREAD), points(&b.repo, THEIRS)), (1, 1));

    // It lasts, and a second call changes nothing.
    let wb = b.f.reopen();
    let again = own(&wb, &data, &[(THREAD, Some(THEIRS))]).await.expect("owned");
    assert_eq!(again, answer);
    let listed = wb.worktrees().expect("worktrees");
    let listed: Vec<_> = listed.iter().map(|tree| tree.thread_id.as_deref()).collect();
    assert_eq!(listed, [Some(THREAD)], "Settings lists it");

    let uncommitted = crate::git::WORKTREE_UNCOMMITTED;
    let refused = wb.remove_worktree(THREAD).await.expect_err("work would be lost");
    assert_eq!(refused, uncommitted);
    assert_eq!(wb.delete_thread(THREAD).await.expect_err("it asks first"), uncommitted);
    assert_eq!(state(&b.repo, &b.dir), b.before);

    let gone = wb.delete_thread_with_options(THREAD, true).await;
    assert_eq!(gone.expect("the person said yes"), Vec::<String>::new());
    assert!(!b.dir.exists(), "the folder goes");
    assert_eq!((points(&b.repo, THREAD), points(&b.repo, THEIRS)), (0, 0));
}

/// Nothing is lost when the work is on a remote, so nothing is asked, and the branch goes too.
#[tokio::test]
async fn a_delete_of_pushed_work_takes_the_folder_and_the_branch() {
    let b = borrowed();
    let data = older_app(&b);
    let remote = b.f.root.join("remote.git").to_string_lossy().into_owned();
    git(&b.repo, &["init", "--quiet", "--bare", &remote]);
    git(&b.repo, &["remote", "add", "origin", &remote]);
    git(&b.dir, &["add", "."]);
    git(&b.dir, &["commit", "--quiet", "-m", "all of it"]);
    git(&b.dir, &["push", "--quiet", "origin", BRANCH]);

    own(&b.f.wb, &data, &[(THREAD, None)]).await.expect("owned");
    assert_eq!(
        b.f.wb.delete_thread(THREAD).await.expect("nothing is lost"),
        Vec::<String>::new()
    );
    assert!(!b.dir.exists());
    let branches = git(&b.repo, &["branch", "--list", BRANCH]);
    assert_eq!(branches, "", "the branch goes");
    assert_eq!(points(&b.repo, THEIRS), 1, "nobody named the other id");
}

#[tokio::test]
async fn nothing_changes_while_the_older_app_or_its_service_runs() {
    let b = borrowed();
    let data = older_app(&b);
    for lock in LOCKS {
        let running = StoreOwner::take_lock(&data.join("run").join(lock)).expect("the older app runs");
        let refused = own(&b.f.wb, &data, &[(THREAD, Some(THEIRS))])
            .await
            .expect_err("it runs");
        assert_eq!(
            (refused.code, refused.param),
            ("other_app_running", Some("otherData")),
            "{lock}"
        );
        assert!(borrows(&b.f.wb, THREAD), "{lock}");
        drop(running);
    }
    own(&b.f.wb, &data, &[(THREAD, None)]).await.expect("closed now");
    assert!(!borrows(&b.f.wb, THREAD));
    for lock in LOCKS {
        StoreOwner::take_lock(&data.join("run").join(lock)).expect("the call lets go of the lock");
    }
}

#[tokio::test]
async fn a_wrong_data_folder_is_refused_and_one_with_no_locks_gets_none() {
    let b = borrowed();
    for wrong in [b.f.root.join("no-such-app"), PathBuf::from("older-app")] {
        let refused = own(&b.f.wb, &wrong, &[(THREAD, None)])
            .await
            .expect_err("no such folder");
        assert_eq!((refused.code, refused.param), ("invalid_request", Some("otherData")));
        assert!(borrows(&b.f.wb, THREAD));
    }
    let data = b.f.root.join("never-ran");
    std::fs::create_dir_all(&data).expect("folder");
    let answer = own(&b.f.wb, &data, &[(THREAD, None)]).await.expect("nothing runs");
    assert_eq!(answer.owned, [THREAD]);
    let made = std::fs::read_dir(&data).expect("folder").count();
    assert_eq!(made, 0, "the call makes nothing in the other app's folder");
}

/// Two sessions on one folder: with two owners, a delete of one would take the other's work.
#[tokio::test]
async fn only_one_session_owns_a_folder_and_it_stays_while_another_works_there() {
    let b = borrowed();
    let data = older_app(&b);
    second_session(&b);
    let answer = own(&b.f.wb, &data, &[(THREAD, None)]).await.expect("owned");
    assert_eq!((answer.owned.as_slice(), left(&answer)), (&[THREAD.into()][..], vec![]));
    assert!(borrows(&b.f.wb, SECOND), "a session that nobody named stays as it was");

    let answer = own(&b.f.wb, &data, &[(THREAD, None), (SECOND, None)])
        .await
        .expect("answered");
    assert_eq!(answer.owned, [THREAD]);
    assert!(
        matches!(left(&answer)[..], [(SECOND, OtherAppsPart::Folder, reason)] if reason.contains(THREAD)),
        "{answer:?}"
    );
    assert!(borrows(&b.f.wb, SECOND));

    // No way to end the owner takes the folder from the second one.
    b.f.wb.remove_worktree(THREAD).await.expect_err("another works there");
    b.archive();
    let rules = Rules {
        archived: true,
        merged: false,
        idle_days: None,
    };
    let report =
        b.f.wb
            .clean_worktrees(&rules, Arc::new(|_: &ThreadSummary, _: &Path| None))
            .await
            .expect("swept");
    let kept: Vec<_> = report.kept.iter().map(|kept| kept.kept.as_deref()).collect();
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(kept, [Some("Another session works in it.")]);
    let said = b.f.wb.delete_thread_with_options(THREAD, true).await.expect("deleted");
    assert!(
        matches!(&said[..], [one] if one.contains("another session works in it")),
        "{said:?}"
    );
    assert_eq!(state(&b.repo, &b.dir), b.before);

    // Then the second one can own it, and takes it with it.
    let answer = own(&b.f.wb, &data, &[(SECOND, None)]).await.expect("owned");
    assert_eq!(answer.owned, [SECOND]);
    let said = b.f.wb.delete_thread_with_options(SECOND, true).await.expect("deleted");
    assert_eq!(said, Vec::<String>::new());
    assert!(!b.dir.exists());
}

/// The saved points of another id go only when the older app says that it is the same session.
#[tokio::test]
async fn a_wrong_older_id_takes_no_saved_points() {
    const ELSEWHERE: &str = "t_00000000cafe";
    let b = borrowed();
    let data = older_app(&b);
    let other = b.f.root.join("trees").join("repo").join("elsewhere");
    let path = other.to_string_lossy().into_owned();
    git(
        &b.repo,
        &["worktree", "add", "--quiet", "-b", "theirs/elsewhere", &path],
    );
    older_session(&b, &data, ELSEWHERE, &other);
    second_session(&b);
    let climbs = format!("{THREAD}/../{THEIRS}");
    let point = |id: &str| format!("{}{:010}", crate::changes_source::checkpoint_prefix(id), 1);
    for id in [ELSEWHERE, SECOND] {
        crate::git::checkpoint(&b.dir, &point(id)).expect("saved point");
    }
    let unread = b.f.root.join("no-store");
    std::fs::create_dir_all(&unread).expect("folder");

    for (data, was, why) in [
        (&data, ELSEWHERE, "another folder"),
        (&data, SECOND, "another session of this app"),
        (&data, "t_00000000dead", "no session"),
        (&data, "t_", "not the id"),
        (&data, climbs.as_str(), "not the id"),
        (&unread, THEIRS, "no sessions to compare"),
    ] {
        let answer = own(&b.f.wb, data, &[(THREAD, Some(was))]).await.expect("answered");
        assert_eq!(answer.owned, [THREAD], "the folder is its own: {was}");
        assert!(
            matches!(left(&answer)[..], [(THREAD, OtherAppsPart::SavedPoints, reason)] if reason.contains(why)),
            "{was}: {answer:?}"
        );
    }
    let mine = b.f.wb.record(THREAD).expect("thread").summary.worktree;
    assert_eq!(mine.expect("a worktree").was, None);
    b.f.wb.delete_thread(SECOND).await.expect("only borrows");
    crate::git::checkpoint(&b.dir, &point(SECOND)).expect("saved point");
    b.f.wb.delete_thread_with_options(THREAD, true).await.expect("deleted");
    let kept = [THREAD, THEIRS, ELSEWHERE, SECOND].map(|id| points(&b.repo, id));
    assert_eq!(kept, [0, 1, 1, 1]);
}

/// A delete takes the folder of its session, so a folder that is no worktree of the repository stays the other app's.
#[tokio::test]
async fn a_folder_that_is_no_worktree_of_the_repository_is_not_owned() {
    let b = borrowed();
    let data = older_app(&b);
    let plain = b.f.root.join("plain");
    std::fs::create_dir_all(&plain).expect("folder");
    for wrong in [&b.repo, &plain] {
        let set = |record: &mut ThreadRecord| {
            record.summary.worktree.as_mut().expect("a worktree").path = wrong.to_string_lossy().into_owned();
        };
        b.f.wb.change(THREAD, set).expect("saved");
        let answer = own(&b.f.wb, &data, &[(THREAD, None), ("t_00000000dead", None)])
            .await
            .expect("answered");
        assert_eq!(answer.owned, Vec::<String>::new());
        let parts: Vec<_> = left(&answer)
            .iter()
            .map(|(session, what, _)| (*session, *what))
            .collect();
        assert_eq!(
            parts,
            [
                (THREAD, &OtherAppsPart::Folder),
                ("t_00000000dead", &OtherAppsPart::Folder)
            ]
        );
        assert!(borrows(&b.f.wb, THREAD));
    }
}
