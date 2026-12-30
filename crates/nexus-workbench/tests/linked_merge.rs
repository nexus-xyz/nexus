//! A subsession's work back into its parent: merge its branch into the branch checked out where the parent works,
//! discard it, or keep one attempt of a fan-out and discard the others (linked/merge.rs). On a real repository: the
//! parent works in the project's folder on `main`, each subsession in a worktree on a branch of its own.

use crate::support;

use std::path::Path;
use std::time::Duration;

use nexus_workbench::event::{SessionAgent, ThreadStatus, ThreadSummary, WbEvent};
use nexus_workbench::linked::merge::MergeOutcome;
use nexus_workbench::{Limits, NewThread, NewWorktree, Wait, WaitMode};
use support::*;

/// The parent reads `child`'s result once it ended, so no automatic turn follows it.
async fn read_result(s: &Setup, parent: &str, child: &str) {
    s.workbench
        .wait_children(
            parent,
            Wait {
                session_ids: Some(vec![child.to_string()]),
                timeout: Duration::from_secs(60),
                mode: WaitMode::All,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

/// The project's folder, where the parent works, with an identity for the merge commit.
fn repo(s: &Setup) -> std::path::PathBuf {
    let repo = s.root.join("repo");
    git(&repo, &["config", "user.name", "T"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    repo
}

fn worktree_of(s: &Setup, id: &str) -> nexus_workbench::event::Worktree {
    thread(&s.workbench, id)
        .worktree
        .unwrap_or_else(|| panic!("{id} has no worktree"))
}

fn commit_in(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("{e}"));
    git(dir, &["add", name]);
    git(dir, &["commit", "--quiet", "-m", name]);
}

/// What `format` says of the commit checked out in `dir`.
fn head(dir: &Path, format: &str) -> String {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["log", "-1", &format!("--format={format}")])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn head_subject(dir: &Path) -> String {
    head(dir, "%s")
}

/// Ends the lead's `relay` turn, and waits until nothing runs in it.
async fn end_turn(s: &Setup, lead: &str) {
    end_relay(s, lead).await;
    until("the lead is idle", || {
        thread(&s.workbench, lead).status == ThreadStatus::Idle
    })
    .await;
}

/// A lead mid-turn (`relay`) that started children `titles` in that one turn, each of whose result it read. The lead's
/// turn still runs.
async fn fan_out(s: &Setup, titles: &[&str]) -> (ThreadSummary, Vec<ThreadSummary>) {
    let lead = root_at_work(s, new_root(&s.project, "relay Plan the release")).await;
    let mut children = Vec::new();
    for title in titles {
        children.push(start(s, &lead.id, SessionAgent::Claude, title, "Count the notes").await);
    }
    for child in &children {
        read_result(s, &lead.id, &child.id).await;
    }
    (lead, children)
}

/// Refused while the parent's agent is in a turn and while the subsession left work uncommitted; once both are clear,
/// the branch merges into `main` with a commit that names the subsession, and the parent's log says so.
#[tokio::test]
async fn a_finished_subsession_merges_into_the_parents_branch_once_both_are_clear() {
    let s = setup("merge-clear", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Totals"]).await;
    let child = &children[0];
    let worktree = worktree_of(&s, &child.id);
    let dir = Path::new(&worktree.path);
    commit_in(dir, "totals.rs", "fn totals() {}\n");

    let refused = s.workbench.merge_subsession(&child.id).await.err().unwrap_or_default();
    assert!(refused.contains("parent's agent is in a turn"), "{refused}");
    end_turn(&s, &lead.id).await;

    std::fs::write(dir.join("left.txt"), "not committed\n").unwrap_or_else(|e| panic!("{e}"));
    let refused = s.workbench.merge_subsession(&child.id).await.err().unwrap_or_default();
    assert!(refused.contains("did not commit (1 file)"), "{refused}");
    std::fs::remove_file(dir.join("left.txt")).unwrap_or_else(|e| panic!("{e}"));

    let merged = s
        .workbench
        .merge_subsession(&child.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let MergeOutcome::Merged { branch, into, .. } = &merged else {
        panic!("{merged:?}");
    };
    assert_eq!((branch.as_str(), into.as_str()), (worktree.branch.as_str(), "main"));
    assert!(repo.join("totals.rs").exists());
    assert_eq!(
        head_subject(&repo),
        format!("Merge subsession \"Totals\" ({})", worktree.branch)
    );
    let notices: Vec<String> = s
        .workbench
        .events(&lead.id, 0)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| match e.event {
            WbEvent::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        notices.contains(&format!(
            "Merged subsession \"Totals\" ({}) into main.",
            worktree.branch
        )),
        "{notices:?}"
    );
    // A root is no subsession.
    assert!(s.workbench.merge_subsession(&lead.id).await.is_err());
    support::cross::done(s).await;
}

/// A conflict with what the parent's branch committed meanwhile is aborted: `main` is as it was, and the paths come
/// back.
#[tokio::test]
async fn a_conflict_comes_back_with_its_paths_and_leaves_the_parent_as_it_was() {
    let s = setup("merge-conflict", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Totals"]).await;
    end_turn(&s, &lead.id).await;
    let worktree = worktree_of(&s, &children[0].id);
    commit_in(Path::new(&worktree.path), "totals.rs", "theirs\n");
    commit_in(&repo, "totals.rs", "ours\n");
    let outcome = s
        .workbench
        .merge_subsession(&children[0].id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        outcome,
        MergeOutcome::Conflict {
            branch: worktree.branch.clone(),
            into: "main".into(),
            paths: vec!["totals.rs".into()],
        }
    );
    assert_eq!(head_subject(&repo), "totals.rs");
    assert!(!repo.join(".git").join("MERGE_HEAD").exists());
    assert_eq!(
        std::fs::read_to_string(repo.join("totals.rs")).unwrap_or_default(),
        "ours\n"
    );
    support::cross::done(s).await;
}

/// "Keep this one" merges the kept attempt and archives its sibling, whose branch stays for the cleanup rules. A
/// discard archives a subsession; a session that is not one is refused.
#[tokio::test]
async fn keeping_one_attempt_merges_it_and_archives_the_others() {
    let s = setup("merge-keep", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    // The same turn starts another subsession on another task: not an attempt at this one, so Keep leaves it.
    let other = start(&s, &lead.id, SessionAgent::Claude, "Changelog", "Write the changelog").await;
    read_result(&s, &lead.id, &other.id).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    assert!(thread(&s.workbench, &a.id).group_id.is_some());
    assert_eq!(
        thread(&s.workbench, &a.id).group_id,
        thread(&s.workbench, &b.id).group_id
    );
    assert_eq!(
        thread(&s.workbench, &a.id).group_id,
        thread(&s.workbench, &other.id).group_id
    );
    let (wa, wb) = (worktree_of(&s, &a.id), worktree_of(&s, &b.id));
    commit_in(Path::new(&wa.path), "a.rs", "a\n");
    commit_in(Path::new(&wb.path), "b.rs", "b\n");

    let kept = s
        .workbench
        .keep_subsession(&a.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(kept.merge, MergeOutcome::Merged { .. }), "{kept:?}");
    assert_eq!(kept.discarded, vec![b.id.clone()]);
    assert!(repo.join("a.rs").exists() && !repo.join("b.rs").exists());
    assert!(thread(&s.workbench, &b.id).archived);
    assert!(!thread(&s.workbench, &a.id).archived);
    assert!(!thread(&s.workbench, &other.id).archived);
    assert!(nexus_workbench::git::has_branch(&repo, &wb.branch));

    s.workbench.discard_subsession(&a.id).unwrap_or_else(|e| panic!("{e}"));
    assert!(thread(&s.workbench, &a.id).archived);
    until_stopped(&s.workbench, &a.id).await;
    assert!(s.workbench.discard_subsession(&lead.id).is_err());
    support::cross::done(s).await;
}

/// A session with no parent, on a branch of its own in a worktree, whose first turn ended.
async fn on_its_own_branch(s: &Setup) -> (ThreadSummary, nexus_workbench::event::Worktree) {
    let new = NewThread {
        worktree: Some(NewWorktree::default()),
        ..new_root(&s.project, "Count the notes")
    };
    let session = root(s, new).await;
    let worktree = worktree_of(s, &session.id);
    (session, worktree)
}

async fn refused(s: &Setup, id: &str) -> String {
    match s.workbench.merge_back(id).await {
        Err(error) => error,
        Ok(outcome) => panic!("{outcome:?}"),
    }
}

/// With no remote, a session's branch goes back into the branch it was made from. The session keeps its branch, its
/// worktree and its place in the list, and its log says what happened.
#[tokio::test]
async fn a_sessions_own_branch_merges_back_and_stays() {
    let s = setup("merge-back", Limits::default());
    let repo = repo(&s);
    let (session, worktree) = on_its_own_branch(&s).await;
    let dir = Path::new(&worktree.path);
    commit_in(dir, "totals.rs", "fn totals() {}\n");

    let merged = s
        .workbench
        .merge_back(&session.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let MergeOutcome::Merged { branch, into, .. } = &merged else {
        panic!("{merged:?}");
    };
    assert_eq!((branch.as_str(), into.as_str()), (worktree.branch.as_str(), "main"));
    assert!(repo.join("totals.rs").exists());
    assert!(dir.join("totals.rs").exists());
    assert!(nexus_workbench::git::has_branch(&repo, &worktree.branch));
    assert!(!thread(&s.workbench, &session.id).archived);
    let notice = format!("Merged {} into main on this computer.", worktree.branch);
    let events = s.workbench.events(&session.id, 0).unwrap_or_default();
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::Notice { text, .. } if *text == notice))
    );
    let again = s.workbench.merge_back(&session.id).await;
    assert!(matches!(again, Ok(MergeOutcome::UpToDate { .. })), "{again:?}");
    // The command of a subsession's card still takes subsessions only.
    assert!(s.workbench.merge_subsession(&session.id).await.is_err());
    support::cross::done(s).await;
}

/// Everything that stands in the way is refused in words, and a conflict comes back with its paths. Both folders are
/// as they were each time.
#[tokio::test]
async fn a_merge_back_that_cannot_happen_changes_nothing() {
    let s = setup("merge-back-refused", Limits::default());
    let repo = repo(&s);
    let (session, worktree) = on_its_own_branch(&s).await;
    let dir = Path::new(&worktree.path);
    commit_in(dir, "totals.rs", "theirs\n");
    commit_in(&repo, "totals.rs", "ours\n");
    let before = (head(&repo, "%H"), head(dir, "%H"));
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).unwrap_or_default();

    std::fs::write(dir.join("left.txt"), "not committed\n").unwrap_or_else(|e| panic!("{e}"));
    let error = refused(&s, &session.id).await;
    assert!(error.contains("did not commit (1 file)"), "{error}");
    assert_eq!(read(dir.join("left.txt")), "not committed\n");
    std::fs::remove_file(dir.join("left.txt")).unwrap_or_else(|e| panic!("{e}"));

    std::fs::write(repo.join("totals.rs"), "mine\n").unwrap_or_else(|e| panic!("{e}"));
    let error = refused(&s, &session.id).await;
    assert!(
        error.contains("The project's folder has uncommitted changes in 1 file"),
        "{error}"
    );
    assert_eq!(read(repo.join("totals.rs")), "mine\n");
    git(&repo, &["checkout", "--quiet", "--", "totals.rs"]);

    git(&repo, &["checkout", "--quiet", "-b", "other"]);
    let error = refused(&s, &session.id).await;
    assert!(
        error.contains("goes into main") && error.contains("has other checked out"),
        "{error}"
    );
    git(&repo, &["checkout", "--quiet", "main"]);

    let outcome = s
        .workbench
        .merge_back(&session.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        outcome,
        MergeOutcome::Conflict {
            branch: worktree.branch.clone(),
            into: "main".into(),
            paths: vec!["totals.rs".into()],
        }
    );
    assert!(!repo.join(".git").join("MERGE_HEAD").exists());
    assert_eq!(
        (read(repo.join("totals.rs")), read(dir.join("totals.rs"))),
        ("ours\n".into(), "theirs\n".into())
    );
    assert_eq!((head(&repo, "%H"), head(dir, "%H")), before);
    support::cross::done(s).await;
}

/// The merge changes the project's folder, so it waits for an agent that works there. A session in that folder has no
/// branch of its own.
#[tokio::test]
async fn a_merge_back_waits_for_an_agent_in_the_projects_folder() {
    let s = setup("merge-back-busy", Limits::default());
    let repo = repo(&s);
    let (session, worktree) = on_its_own_branch(&s).await;
    commit_in(Path::new(&worktree.path), "totals.rs", "fn totals() {}\n");
    let lead = root_at_work(&s, new_root(&s.project, "relay Plan the release")).await;
    let error = refused(&s, &session.id).await;
    assert!(error.contains("Another agent works in the project's folder"), "{error}");
    assert!(!repo.join("totals.rs").exists());
    end_turn(&s, &lead.id).await;
    let error = refused(&s, &lead.id).await;
    assert!(error.contains("has no branch of its own"), "{error}");
    let merged = s.workbench.merge_back(&session.id).await;
    assert!(matches!(merged, Ok(MergeOutcome::Merged { .. })), "{merged:?}");
    support::cross::done(s).await;
}
