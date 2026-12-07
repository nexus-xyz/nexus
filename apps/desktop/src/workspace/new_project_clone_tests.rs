//! Local mode's "Make it on this computer" with repositories picked, drawn: each one is cloned into the project's
//! folder, then the folder is added; a failed clone keeps the dialog with Retry and "Open project".
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use harness::*;
use serde_json::json;

use super::Workspace;
use super::new_project::{Load, NewProjectDialog};
use crate::models::local_clone::{CloneState, Cloner};
use crate::projects_mode::Mode;

/// Each clone asked for, as `owner/name` and folder.
type Asked = Arc<Mutex<Vec<(String, PathBuf)>>>;

/// A stand-in for git: it makes `<folder>/<name>/.git`, or fails for `fail` the first time.
fn cloner(asked: &Asked, fail: Option<&'static str>) -> Cloner {
    let (asked, failed_once) = (asked.clone(), Arc::new(Mutex::new(false)));
    Arc::new(
        move |full_name: &str, folder: &Path, progress: &(dyn Fn(String, Option<u8>) + Sync)| {
            asked
                .lock()
                .unwrap()
                .push((full_name.to_string(), folder.to_path_buf()));
            progress("Receiving objects".into(), Some(50));
            let mut failed = failed_once.lock().unwrap();
            if fail == Some(full_name) && !*failed {
                *failed = true;
                return Err("Permission denied".into());
            }
            let name = full_name.rsplit('/').next().unwrap();
            std::fs::create_dir_all(folder.join(name).join(".git")).map_err(|error| error.to_string())
        },
    )
}

/// Local mode, the dialog open with its lists read, named Checkout, in a new folder, and `names` picked.
fn ready<'a>(
    org: &str,
    names: &[&str],
    cloner: Cloner,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    Arc<BackendFixture>,
    PathBuf,
    &'a mut VisualTestContext,
) {
    let (workspace, backend, cx) = fixture(cx);
    read(&workspace, account(org, "p1"), cx);
    answer(&backend, PROBE_PATH, refused(404, "not_found"), cx);
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.org_scope.projects_mode.read(cx).mode()),
        Mode::Local
    );
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_project(window, cx));
    cx.run_until_parked();
    answer(&backend, LINKED_REPOS, Ok(linked()), cx);
    answer(&backend, ORG_MEMBERS, Ok(json!({"members": []})), cx);
    answer(&backend, TEAMS, Ok(json!({"teams": []})), cx);
    let folder = crate::paths::test_root().join(format!("clone-{}", uuid::Uuid::new_v4().simple()));
    let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    let picked = folder.clone();
    dialog(&workspace, cx).update_in(cx, |dialog, window, cx| {
        dialog
            .name
            .update(cx, |state, cx| state.set_value("Checkout", window, cx));
        dialog.chosen_folder = Some(picked);
        dialog.cloner = cloner;
        let Load::Ready(linked) = dialog.linked.clone() else {
            panic!("linked")
        };
        for name in &names {
            let repo = linked.iter().find(|repo| &repo.full_name == name).unwrap().clone();
            dialog.toggle_repo(repo, cx);
        }
    });
    cx.run_until_parked();
    (workspace, backend, folder, cx)
}

fn open_dialog(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Entity<NewProjectDialog>> {
    workspace.read_with(cx, |workspace, _| {
        workspace.groups.new_project.as_ref().map(|(dialog, _)| dialog.clone())
    })
}

fn dialog(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<NewProjectDialog> {
    open_dialog(workspace, cx).expect("the dialog")
}

fn make_here(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    dialog(workspace, cx).update_in(cx, |dialog, _, cx| dialog.make_here(cx));
    cx.run_until_parked();
}

/// This build's runner, so the window can add the folder as a project.
fn with_runner(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let data = crate::paths::test_root().join(format!("runner-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&data).unwrap();
    let scope = workspace.read_with(cx, |workspace, _| workspace.code_scope.clone().unwrap_or_default());
    let (runner, _events) = crate::code_run::test_runner(data, &scope);
    workspace.update(cx, |workspace, _| workspace.runner = Some(std::rc::Rc::new(runner)));
}

#[gpui_kit::test]
fn make_here_clones_each_picked_repository_into_the_folder_then_adds_it(cx: &mut TestAppContext) {
    let asked = Asked::default();
    let (workspace, _backend, folder, cx) = ready("clone-all", &["acme/web", "acme/notes"], cloner(&asked, None), cx);
    with_runner(&workspace, cx);
    make_here(&workspace, cx);
    assert_eq!(
        *asked.lock().unwrap(),
        vec![
            ("acme/web".to_string(), folder.clone()),
            ("acme/notes".to_string(), folder.clone())
        ],
        "one at a time, in the order picked, into the project's folder"
    );
    assert!(folder.join("web/.git").is_dir() && folder.join("notes/.git").is_dir());
    assert!(open_dialog(&workspace, cx).is_none(), "then the folder is the project");
}

#[gpui_kit::test]
fn a_failed_clone_keeps_the_dialog_with_retry_and_open_project(cx: &mut TestAppContext) {
    let asked = Asked::default();
    let (workspace, _backend, folder, cx) = ready(
        "clone-failed",
        &["acme/web", "acme/notes"],
        cloner(&asked, Some("acme/web")),
        cx,
    );
    make_here(&workspace, cx);
    let open = dialog(&workspace, cx);
    let web = open.read_with(cx, |dialog, _| {
        let clones = dialog.clones.as_ref().expect("the clones");
        assert_eq!(clones.failed(), 1);
        assert!(!dialog.cloning());
        let web = clones.repos.iter().find(|repo| repo.full_name == "acme/web").unwrap();
        assert_eq!(web.state, CloneState::Failed("Permission denied".into()));
        web.key.clone()
    });
    assert!(folder.join("notes/.git").is_dir(), "the others still clone");
    assert!(drawn(cx, "new-project-clone-retry"));
    assert!(drawn(cx, "new-project-clone-open"));
    let failed: &'static str = Box::leak(format!("new-project-clone-failed-{web}").into_boxed_str());
    assert!(drawn(cx, failed), "it says why");
    // The fields are locked: a repository can't be taken off.
    open.update_in(cx, |dialog, _, cx| {
        let repo = dialog.repos[0].clone();
        dialog.toggle_repo(repo, cx);
        assert_eq!(dialog.repos.len(), 2);
    });
    // Retry clones only the one that failed.
    with_runner(&workspace, cx);
    open.update_in(cx, |dialog, _, cx| dialog.retry_clones(cx));
    cx.run_until_parked();
    let names: Vec<String> = asked.lock().unwrap().iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(names, ["acme/web", "acme/notes", "acme/web"]);
    assert!(folder.join("web/.git").is_dir());
    assert!(open_dialog(&workspace, cx).is_none(), "all cloned: the project is made");
}

#[gpui_kit::test]
fn open_project_after_a_failure_makes_it_with_what_was_cloned(cx: &mut TestAppContext) {
    let asked = Asked::default();
    let (workspace, _backend, folder, cx) = ready("clone-open", &["acme/web"], cloner(&asked, Some("acme/web")), cx);
    with_runner(&workspace, cx);
    make_here(&workspace, cx);
    assert!(open_dialog(&workspace, cx).is_some(), "the failure keeps the dialog");
    dialog(&workspace, cx).update_in(cx, |dialog, _, cx| dialog.open_cloned(cx));
    cx.run_until_parked();
    assert!(folder.is_dir());
    assert!(open_dialog(&workspace, cx).is_none(), "the folder is the project");
}
