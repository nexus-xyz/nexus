//! Cloud picked for a project on this computer keeps the project: its repository is checked against GitHub's list while
//! the chip turns its ring, and the project menu opens only when the project can't run in the cloud, saying why.
//! Drawn against a scripted Backend.
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use futures::channel::mpsc;
use gpui_kit::{Entity, SharedString, Task, TestAppContext, VisualTestContext};
use nexus_cloud::desktop::{ClaudeAccount, CloudAvailability, GithubAccount, RepositoryList};
use nexus_desktop_new_session::chips::ChipMark;
use test_backend::BackendFixture;

use super::{Verdict, checking_line, no_repository_line, unseen_line, verdict};
use crate::cloud::{CloudAccount, CloudRepo};
use crate::code::CodeProject;
use crate::workspace::cloud_default::InProject;
use crate::workspace::cloud_view::set_cloud_for_test;
use crate::workspace::gateway_chat::tests::account as identity;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::new_code::LaunchMenu;
use crate::workspace::overlay::OverlaySlot as _;
use crate::workspace::{Auth, Workspace};

fn repo(name: &str) -> CloudRepo {
    CloudRepo {
        name: name.into(),
        url: format!("https://github.com/{name}"),
        private: false,
        pushed_at: None,
    }
}

fn list(names: &[&str], complete: bool) -> super::GithubRead {
    Some(Ok(std::rc::Rc::new(RepositoryList {
        repos: names.iter().map(|name| repo(name)).collect(),
        complete,
    })))
}

#[test]
fn the_verdict_reads_githubs_list() {
    let web = repo("acme/web");
    assert_eq!(verdict(&web, &None), Verdict::Checking, "still read");
    assert_eq!(verdict(&web, &list(&["acme/web"], true)), Verdict::Ready);
    assert_eq!(
        verdict(&repo("Acme/Web"), &list(&["acme/web"], true)),
        Verdict::Ready,
        "GitHub names are not case-sensitive"
    );
    assert_eq!(verdict(&web, &list(&["acme/pay"], true)), Verdict::Unseen);
    assert_eq!(
        verdict(&web, &list(&["acme/pay"], false)),
        Verdict::Ready,
        "a list cut short can't say it is missing"
    );
    assert_eq!(
        verdict(&web, &Some(Err(SharedString::from("GitHub didn't answer.")))),
        Verdict::Unread
    );
}

fn cloud_account() -> CloudAccount {
    CloudAccount {
        availability: CloudAvailability {
            available: true,
            reason: None,
        },
        claude: ClaudeAccount {
            connected: true,
            hint: None,
            saved_at: None,
        },
        claude_accounts: Vec::new(),
        github: GithubAccount {
            connected: true,
            user: None,
            saved_at: None,
            via: Some("connector".into()),
        },
    }
}

/// A project's own folder: it holds all the project's repositories and is no git checkout, so it has no remote.
fn project_folder() -> CodeProject {
    CodeProject {
        id: "f-xyz".into(),
        name: "nexus-xyz".into(),
        branch: None,
        pinned: false,
        remotes: Vec::new(),
        sessions: Vec::new(),
        machine: None,
        added_at: 1,
        empty_workspace: false,
    }
}

/// New session on this computer in `folder`, signed in, as if this build ran the cloud machines, in Gateway project
/// `project` when one is given. The cloud setup is read and done.
fn on_this_computer(
    folder: CodeProject,
    project: Option<InProject>,
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    set_cloud_for_test(true);
    let backend = BackendFixture::new();
    let (_, events) = mpsc::unbounded();
    let (_, arrivals) = mpsc::unbounded();
    let id = folder.id.clone();
    let (workspace, cx) = cx.add_window_view(move |window, cx| {
        let mut workspace =
            Workspace::with_machine_source(backend, events, arrivals, false, MachineSource::isolated(), window, cx);
        workspace._code_poll = Task::ready(());
        workspace._inbox_polls = [Task::ready(()), Task::ready(())];
        workspace.auth = Auth::SignedIn;
        workspace.org_scope.put_account(Some(identity("acme", "ada")), cx);
        workspace.projects = vec![folder];
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_code_in(id, window, cx));
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.cloud_ui.project = project;
        workspace.cloud_ui.account = Some(Ok(cloud_account()));
        cx.notify();
    });
    (workspace, cx)
}

fn nexus_project() -> InProject {
    InProject {
        id: "prj_nexus".into(),
        name: "Nexus".into(),
        repo: Some(repo("acme/web")),
        keys: vec!["github.com/acme/web".into(), "github.com/acme/pay".into()],
    }
}

/// Cloud picked in Runs on, as its row does. This test build has no cloud client, so the setup read `pick_cloud`
/// starts answers "not here" at once: the setup is put back as read and done.
fn pick_cloud(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Cloud, cx);
        workspace.pick_cloud(window, cx);
        workspace.cloud_ui.account = Some(Ok(cloud_account()));
    });
}

/// GitHub's list lands, as `load_cloud_repos` hands it on.
fn github_answers(workspace: &Entity<Workspace>, read: super::GithubRead, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.cloud_ui.repos = read;
        workspace.settle_cloud_check(window, cx);
    });
}

fn menu_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| {
        workspace.overlay.launch_menu() == Some(LaunchMenu::Project)
    })
}

fn mark(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<ChipMark> {
    workspace.read_with(cx, |workspace, cx| workspace.project_mark(cx).map(|(mark, _)| mark))
}

fn blocker(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace.cloud_blocker(cx).map(|line| line.to_string())
    })
}

/// The bug: a project's folder has no remote, so picking Cloud dropped the project and opened the menu. It keeps the
/// project's repository now, checks it, and opens nothing.
#[gpui_kit::test]
fn cloud_keeps_a_project_folder_and_checks_it(cx: &mut TestAppContext) {
    let (workspace, cx) = on_this_computer(project_folder(), Some(nexus_project()), cx);
    pick_cloud(&workspace, cx);
    assert!(
        !menu_open(&workspace, cx),
        "the project menu stays closed while it checks"
    );
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.cloud_ui.on);
        let picked = workspace.cloud_ui.repo.as_ref().map(|repo| repo.name.clone());
        assert_eq!(picked.as_deref(), Some("acme/web"), "the project's first repository");
    });
    assert_eq!(
        mark(&workspace, cx),
        Some(ChipMark::Checking),
        "the chip turns its ring"
    );
    assert_eq!(
        blocker(&workspace, cx).as_deref(),
        Some(checking_line("Nexus").as_str()),
        "Send waits for the check"
    );
    github_answers(&workspace, list(&["acme/web", "acme/pay"], true), cx);
    assert!(!menu_open(&workspace, cx), "it can run in the cloud: nothing opens");
    assert_eq!(mark(&workspace, cx), None, "the folder icon is back");
    assert_eq!(blocker(&workspace, cx), None, "Send goes");
}

/// The note a waiting Send left goes once the check is answered.
#[gpui_kit::test]
fn the_waiting_note_goes_with_the_check(cx: &mut TestAppContext) {
    let (workspace, cx) = on_this_computer(project_folder(), Some(nexus_project()), cx);
    pick_cloud(&workspace, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(!workspace.start_cloud("Fix the login".into(), window, cx), "Send waits");
    });
    let note = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.composer.state(cx).note.as_ref().map(|note| note.to_string())
        })
    };
    assert_eq!(note(&workspace, cx).as_deref(), Some(checking_line("Nexus").as_str()));
    github_answers(&workspace, list(&["acme/web"], true), cx);
    assert_eq!(note(&workspace, cx), None);
}

/// GitHub's whole list does not have the repository: the menu opens, its first line says why, and the chip shows the
/// alert. A repository picked from the list ends it.
#[gpui_kit::test]
fn a_repository_github_cant_see_opens_the_menu_with_the_reason(cx: &mut TestAppContext) {
    let (workspace, cx) = on_this_computer(project_folder(), Some(nexus_project()), cx);
    pick_cloud(&workspace, cx);
    github_answers(&workspace, list(&["acme/pay"], true), cx);
    assert!(menu_open(&workspace, cx), "the menu opens: the next thing to pick");
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.cloud_ui.menu_reason.as_ref().map(|line| line.to_string()),
            Some(unseen_line("acme/web"))
        );
    });
    // The menu, drawn settled: a menu takes its measured side after its first frame (`menu_side.rs`).
    workspace.update(cx, |_, cx| cx.set_reduce_motion(true));
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    assert!(
        cx.debug_bounds("launch-project-cloud-reason").is_some(),
        "the reason heads the menu"
    );
    assert_eq!(mark(&workspace, cx), Some(ChipMark::Attention));
    assert_eq!(blocker(&workspace, cx), Some(unseen_line("acme/web")), "Send can't go");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.pick_repo(repo("acme/pay"), window, cx)
    });
    assert!(!menu_open(&workspace, cx));
    assert_eq!(mark(&workspace, cx), None);
    assert_eq!(blocker(&workspace, cx), None);
    workspace.read_with(cx, |workspace, _| assert!(workspace.cloud_ui.menu_reason.is_none()));
}

/// A list GitHub cut short can't say the repository is missing, and a failed read says nothing of it: neither opens
/// the menu nor holds Send. A failed read leaves the alert on the chip, which says it was not checked.
#[gpui_kit::test]
fn an_unsure_answer_never_blocks_the_start(cx: &mut TestAppContext) {
    let (workspace, cx) = on_this_computer(project_folder(), Some(nexus_project()), cx);
    pick_cloud(&workspace, cx);
    github_answers(&workspace, list(&["acme/pay"], false), cx);
    assert!(!menu_open(&workspace, cx), "cut short");
    assert_eq!(mark(&workspace, cx), None);
    assert_eq!(blocker(&workspace, cx), None);

    let (workspace, cx) = on_this_computer(project_folder(), Some(nexus_project()), cx);
    pick_cloud(&workspace, cx);
    github_answers(&workspace, Some(Err("GitHub didn't answer.".into())), cx);
    assert!(!menu_open(&workspace, cx), "failed read");
    assert_eq!(mark(&workspace, cx), Some(ChipMark::Attention));
    assert_eq!(blocker(&workspace, cx), None);
}

/// A folder with its own GitHub remote takes it to the cloud, checked the same way.
#[gpui_kit::test]
fn a_folder_with_a_remote_goes_with_it(cx: &mut TestAppContext) {
    let mut folder = project_folder();
    folder.remotes = vec!["https://github.com/acme/pay".into()];
    let (workspace, cx) = on_this_computer(folder, None, cx);
    pick_cloud(&workspace, cx);
    assert!(!menu_open(&workspace, cx));
    workspace.read_with(cx, |workspace, _| {
        let picked = workspace.cloud_ui.repo.as_ref().map(|repo| repo.name.clone());
        assert_eq!(picked.as_deref(), Some("acme/pay"));
    });
    assert_eq!(mark(&workspace, cx), Some(ChipMark::Checking));
    github_answers(&workspace, list(&["acme/pay"], true), cx);
    assert_eq!(mark(&workspace, cx), None);
}

/// A folder with no GitHub repository and no project to take one from can't run in the cloud: the menu opens at once,
/// and says why.
#[gpui_kit::test]
fn a_folder_with_no_repository_opens_the_menu_saying_why(cx: &mut TestAppContext) {
    let (workspace, cx) = on_this_computer(project_folder(), None, cx);
    pick_cloud(&workspace, cx);
    assert!(menu_open(&workspace, cx));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.cloud_ui.menu_reason.as_ref().map(|line| line.to_string()),
            Some(no_repository_line("nexus-xyz"))
        );
    });
    assert_eq!(mark(&workspace, cx), None, "nothing to check");
    // Back on this computer, the reason goes.
    workspace.update_in(cx, |workspace, _, cx| workspace.leave_cloud(cx));
    workspace.read_with(cx, |workspace, _| assert!(workspace.cloud_ui.menu_reason.is_none()));
}
