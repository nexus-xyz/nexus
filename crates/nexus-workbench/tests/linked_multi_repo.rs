//! Subsessions in a project whose folder is not a git repository but holds several. `start_session` makes the child's
//! worktree from one of them: the one `repo` names, else the one its parent works in, else the only one; when none of
//! those settles it, the start is refused, with the names, before any session is saved. A project that is a
//! repository works as before.

use crate::support;

use std::path::{Path, PathBuf};

use nexus_workbench::event::{SessionAgent, ThreadSummary};
use nexus_workbench::{Limits, NewWorktree, OrchCode, StartChild};
use support::*;

/// A workbench over a project folder that is no repository, holding the repositories `repos` (one commit on `main`
/// each) and a plain folder `notes`.
fn multi(name: &str, repos: &[&str]) -> Setup {
    let s = setup_with(name, Limits::default(), false, |config| config);
    let folder = project_folder(&s);
    std::fs::create_dir_all(folder.join("notes")).unwrap_or_else(|e| panic!("{e}"));
    for repo in repos {
        let path = folder.join(repo);
        std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{e}"));
        git(&path, &["init", "--quiet", "--initial-branch", "main"]);
        git(&path, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    }
    s
}

fn project_folder(s: &Setup) -> PathBuf {
    s.root.join("repo")
}

fn in_repo(prompt: &str, repo: &str) -> StartChild {
    StartChild {
        repo: Some(repo.into()),
        ..child(SessionAgent::Claude, prompt)
    }
}

/// The repository whose worktree `dir` is: the folder holding its common `.git`.
fn repository_of(dir: &Path) -> PathBuf {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let common = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    common.parent().map(Path::to_path_buf).unwrap_or(common)
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The child's worktree is made from `repo`, under `<worktrees>/<repo>/`, and its agent runs there.
fn assert_made_from(s: &Setup, child: &ThreadSummary, repo: &str) {
    let worktree = child.worktree.clone().unwrap_or_else(|| panic!("no worktree"));
    let path = PathBuf::from(&worktree.path);
    assert_eq!(path.parent(), Some(s.root.join("worktrees").join(repo).as_path()));
    assert_eq!(real(&repository_of(&path)), real(&project_folder(s).join(repo)));
    let launch = launches_of(s, &child.id).pop().unwrap_or_else(|| panic!("a launch"));
    assert_eq!(launch.cwd, path);
}

#[tokio::test]
async fn a_named_repository_is_the_setup_scripts_root() {
    let s = multi("multi-named", &["api", "web"]);
    s.workbench
        .set_project_setup(
            &s.project,
            Some(script(
                "printf %s \"$NEXUS_PROJECT_ROOT\" > root-marker",
                "echo %NEXUS_PROJECT_ROOT%> root-marker",
            )),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let done = finished_child(&s, &lead.id, in_repo("Fix the page", "web")).await;
    assert_made_from(&s, &done, "web");
    let path = PathBuf::from(&done.worktree.clone().unwrap_or_else(|| panic!("worktree")).path);
    let root_seen = std::fs::read_to_string(path.join("root-marker")).unwrap_or_else(|e| panic!("{e}"));
    // cmd's `echo` ends the line.
    assert_eq!(PathBuf::from(root_seen.trim_end()), project_folder(&s).join("web"));
    support::cross::done(s).await;
}

#[tokio::test]
async fn a_child_works_in_the_repository_its_parent_works_in() {
    let s = multi("multi-parent", &["api", "web"]);
    let mut new = new_root(&s.project, "Plan the release");
    new.worktree = Some(NewWorktree {
        repo: Some("api".into()),
        ..NewWorktree::default()
    });
    let lead = root(&s, new).await;
    let lead_tree = lead.worktree.clone().unwrap_or_else(|| panic!("the lead's worktree"));
    assert_eq!(
        real(&repository_of(Path::new(&lead_tree.path))),
        real(&project_folder(&s).join("api"))
    );
    let done = finished_child(&s, &lead.id, child(SessionAgent::Claude, "Add the endpoint")).await;
    assert_made_from(&s, &done, "api");
    // A child of that child goes on in the same repository.
    let below = finished_child(&s, &done.id, child(SessionAgent::Claude, "Test the endpoint")).await;
    assert_made_from(&s, &below, "api");
    support::cross::done(s).await;
}

#[tokio::test]
async fn an_unclear_or_unknown_repository_is_refused_before_any_session() {
    let s = multi("multi-refused", &["api", "web"]);
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let before = s.workbench.threads().unwrap_or_default().len();

    let (code, message) = support::cross::refused(&s, &lead.id, child(SessionAgent::Claude, "Fix it")).await;
    assert_eq!(code, OrchCode::BadInput);
    assert_eq!(
        message,
        format!(
            "{} holds several repositories. Name the one to work in with repo: api, web.",
            project_folder(&s).display()
        )
    );
    let (code, message) = support::cross::refused(&s, &lead.id, in_repo("Fix it", "notes")).await;
    assert_eq!(code, OrchCode::BadInput);
    assert_eq!(message, "notes is not a repository in this session's folder.");
    assert_eq!(s.workbench.threads().unwrap_or_default().len(), before);
    assert!(worktrees_in(&s.root.join("worktrees")).is_empty());

    // list_projects names the repositories to pass.
    let listed = s
        .workbench
        .list_projects(&lead.id, None, 50)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let project = listed["projects"]
        .as_array()
        .and_then(|projects| projects.iter().find(|project| project["id"] == s.project.as_str()))
        .unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(project["repos"], serde_json::json!(["api", "web"]));
    support::cross::done(s).await;
}

#[tokio::test]
async fn a_project_that_is_a_repository_lists_no_repos() {
    let s = setup("multi-single", Limits::default());
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let listed = s
        .workbench
        .list_projects(&lead.id, None, 50)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(listed["projects"][0].get("repos").is_none(), "{listed}");
    support::cross::done(s).await;
}

/// A folder that holds several repositories has no agent settings of its own, so no session card asks to trust it
/// (`ClaudeTrust::asks` is false), yet its sessions start nothing until it is trusted. The answer is the folder's: once
/// the person trusts the project (the project menu's Trust project), a session there starts a subsession in one of its
/// repositories, and the child is in the same project.
#[tokio::test]
async fn a_folder_of_repositories_is_trusted_as_one_project() {
    let s = multi("multi-trust", &["api", "web"]);
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    db.execute("delete from project_claude_trust where project_id = ?1", [&s.project])
        .unwrap_or_else(|e| panic!("{e}"));
    let trust = s.workbench.claude_trust(&s.project).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(trust.trusted, None);
    assert!(!trust.asks(), "nothing in the folder would turn on: no card asks");

    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let (code, message) = support::cross::refused(&s, &lead.id, in_repo("Fix the page", "web")).await;
    assert_eq!(code, OrchCode::ProjectUntrusted);
    assert!(message.contains("needs a trust decision"), "{message}");
    assert!(message.contains("choose Trust project"), "{message}");

    s.workbench
        .set_claude_trust(&s.project, true)
        .unwrap_or_else(|e| panic!("{e}"));
    let done = finished_child(&s, &lead.id, in_repo("Fix the page", "web")).await;
    assert_made_from(&s, &done, "web");
    assert_eq!(
        done.project_id, s.project,
        "the child is in the folder's project, whose answer it shares"
    );
    // And the child, in the same project, may start its own.
    finished_child(&s, &done.id, in_repo("Check the API", "api")).await;
    support::cross::done(s).await;
}

/// The settings of a repository in a folder of repositories are asked about with the folder (what the session card
/// says it would turn on), and once the person trusts the project, a worktree of that repository loads them: it is
/// compared with the repository it was made from, not with the folder, which has no settings of its own.
#[tokio::test]
async fn a_trusted_folder_of_repositories_loads_each_repository_s_settings() {
    let s = multi("multi-trust-settings", &["api", "web"]);
    let web = project_folder(&s).join("web");
    std::fs::create_dir_all(web.join(".claude")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        web.join(".claude/settings.json"),
        r#"{"permissions":{"allow":["Bash(npm test)"]}}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    git(&web, &["add", "--force", ".claude/settings.json"]);
    git(&web, &["commit", "--quiet", "-m", "Allow the tests"]);

    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    db.execute("delete from project_claude_trust where project_id = ?1", [&s.project])
        .unwrap_or_else(|e| panic!("{e}"));
    let trust = s.workbench.claude_trust(&s.project).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(trust.found.allowed, 1, "{trust:?}");
    assert!(trust.asks(), "the card asks about the repository's settings");

    s.workbench
        .set_claude_trust(&s.project, true)
        .unwrap_or_else(|e| panic!("{e}"));
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let done = finished_child(&s, &lead.id, in_repo("Fix the page", "web")).await;
    assert_made_from(&s, &done, "web");
    let launch = launches_of(&s, &done.id).pop().unwrap_or_else(|| panic!("a launch"));
    assert!(
        !launch.args.windows(2).any(|args| args == ["--setting-sources", "user"]),
        "a trusted project's repository loads its own settings: {:?}",
        launch.args
    );
    support::cross::done(s).await;
}
