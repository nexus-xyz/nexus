//! Cloud by default (`cloud_default.rs`) against a scripted Backend: each state of New session in a Gateway project,
//! the default in the cloud whatever the setup status, the default following Nexus back online, the pick kept only
//! when the person changed it, a repository start left as it was with projects on and off, a refused start back on
//! this computer with the message, a cloud session placed by its project, and Local mode with no project call.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_cloud::desktop::{ClaudeAccount, CloudAvailability, GithubAccount};
use nexus_desktop_new_session::host::NewSessionHost as _;
use nexus_desktop_new_session::machine_menu::{DefaultPlace, MachinePick, SetDefault};
use serde_json::json;

use super::cloud_default::{InProject, RunDefault, Why};
use super::new_code::LaunchMenu;
use super::overlay::{Overlay, OverlaySlot as _};
use super::project_page::Tab;
use super::{View, Workspace};
use crate::cloud::{CloudAccount, CloudRepo};
use crate::code::CodeProject;
use crate::projects_mode::Mode;
use harness::*;
use nexus_client::projects::setup;

/// The harness's window, which also follows the projects model for the cloud default, as outside tests.
fn window(
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    std::sync::Arc<BackendFixture>,
    &mut VisualTestContext,
) {
    let (workspace, backend, cx) = fixture(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let projects_mode = workspace.org_scope.projects_mode.clone();
        let follow = cx.observe_in(&projects_mode, window, |this, _, window, cx| {
            this.follow_cloud_default(window, cx)
        });
        workspace._subscriptions.push(follow);
    });
    (workspace, backend, cx)
}

fn status(value: &str) -> serde_json::Value {
    json!({"status": value, "currentVersion": 4, "verifiedVersion": 4})
}

/// Gateway mode with the seeded list (`web`, `pay`), each project's status as given, and this computer's folders: each
/// project's own folder is linked to it.
fn gateway_ready(
    workspace: &Entity<Workspace>,
    backend: &BackendFixture,
    web: &str,
    pay: &str,
    cx: &mut VisualTestContext,
) {
    workspace.update(cx, |workspace, _| {
        workspace.projects = folders();
        workspace.groups.groups.set_gateway_link("f-web", "web");
        workspace.groups.groups.set_gateway_link("f-pay", "pay");
    });
    gateway(workspace, backend, "acme", cx);
    answer(backend, &setup("web"), Ok(status(web)), cx);
    answer(backend, &setup("pay"), Ok(status(pay)), cx);
}

fn folders() -> Vec<CodeProject> {
    vec![
        folder("f-web", Some("https://github.com/acme/web")),
        folder("f-pay", Some("https://github.com/acme/payments")),
        folder("f-notes", Some("https://github.com/acme/notes")),
    ]
}

fn open_in(workspace: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) {
    let folder = folder.to_string();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_new_code_in(folder, window, cx)
    });
    cx.run_until_parked();
}

fn on_cloud(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| workspace.cloud_ui.on)
}

fn project_start(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace.project_start(cx).map(|project| project.id)
    })
}

/// Where a new session in `project` runs when nobody picked, as the window sees it.
fn run_default(workspace: &Workspace, project: &InProject, cx: &gpui_kit::App) -> RunDefault {
    let mode = workspace.org_scope.projects_mode.read(cx);
    workspace.cloud_ui.run_default(project, mode, &workspace.groups.groups)
}

fn chip(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace.default_chip(cx).map(|chip| chip.to_string())
    })
}

/// Open the runs-on chip's menu, drawn settled: a test frame has no animation to run.
fn open_runs_on(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, _, cx| {
        cx.set_reduce_motion(true);
        workspace.open_overlay(Overlay::LaunchMenu(LaunchMenu::Machine));
        cx.notify();
    });
    cx.run_until_parked();
    // A menu opens below its chip on its first frame and takes its measured side after (`menu_side.rs`).
    for _ in 0..3 {
        draw(cx);
        cx.run_until_parked();
    }
}

/// A project whose setup was never checked: Runs on tags Cloud as the default, with no line that sends the person to
/// Setup first. Its footer holds Set default….
#[gpui_kit::test]
fn runs_on_never_sends_the_person_to_setup_first(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "unknown", cx);
    open_in(&workspace, "f-pay", cx);
    // What Runs on draws (`machine_menu_tests` draws each part): Cloud tagged, Set default… with no line.
    let default = workspace.update(cx, |workspace, cx| workspace.menu_default(cx));
    assert_eq!(
        default,
        (Some(DefaultPlace::Cloud), SetDefault::Shown { why: None }),
        "Cloud carries the tag, and no line keeps the session here"
    );
}

/// Set default… opens the project's settings on This computer, with the focus on where new sessions run.
#[gpui_kit::test]
fn set_default_opens_this_computer_on_where_new_sessions_run(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "unknown", cx);
    open_in(&workspace, "f-web", cx);
    open_runs_on(&workspace, cx);
    // The pick Set default… sends (`machine_menu_tests` clicks it).
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.pick_machine(MachinePick::SetDefault, window, cx)
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.overlay.launch_menu().is_none(), "Runs on closed");
        let page = workspace
            .org_scope
            .project_ui
            .page()
            .expect("the project's settings")
            .read(cx);
        assert_eq!(page.gateway_id(), Some("web"));
        assert_eq!(page.tab, Tab::Computer);
        assert!(page.runs_focus.is_focused(window), "the focus is on New sessions run");
    });
}

#[gpui_kit::test]
fn a_new_project_starts_in_the_cloud_with_no_choice(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "unknown", "unknown", cx);
    open_in(&workspace, "f-web", cx);
    assert!(on_cloud(&workspace, cx), "no setup checked: the cloud, with no pick");
    assert_eq!(
        project_start(&workspace, cx).as_deref(),
        Some("web"),
        "Gateway starts it from the project"
    );
    assert_eq!(
        chip(&workspace, cx).as_deref(),
        Some("Web App's default"),
        "board N-READY-B"
    );
    workspace.read_with(cx, |workspace, _| {
        let repo = workspace.cloud_ui.repo.as_ref().map(|repo| repo.url.clone());
        assert_eq!(
            repo.as_deref(),
            Some("https://github.com/acme/web"),
            "the folder's own repository"
        );
    });
}

#[gpui_kit::test]
fn every_setup_status_runs_in_the_cloud(cx: &mut TestAppContext) {
    for state in ["ok", "unknown", "verifying", "failed"] {
        // A fixed agent catalog: New session reads none from the code thread.
        let _agents = crate::code_run::fixture_agents(Vec::new());
        let (workspace, backend, cx) = window(cx);
        gateway_ready(&workspace, &backend, "ok", state, cx);
        open_in(&workspace, "f-pay", cx);
        assert!(on_cloud(&workspace, cx), "{state}: the cloud");
        assert_eq!(project_start(&workspace, cx).as_deref(), Some("pay"), "{state}");
        assert!(
            !waits(&backend, &setup("pay")),
            "{state}: New session reads no setup status"
        );
        workspace.read_with(cx, |workspace, cx| {
            let project = workspace.cloud_ui.project.clone().expect("in the project");
            assert_eq!(run_default(workspace, &project, cx), RunDefault::Cloud, "{state}");
        });
    }
}

/// The cloud account as Gateway's list left it: available, or off for `reason`.
fn cloud_reads(workspace: &Entity<Workspace>, reason: Option<&str>, cx: &mut VisualTestContext) {
    let account = CloudAccount {
        availability: CloudAvailability {
            available: reason.is_none(),
            reason: reason.map(str::to_string),
        },
        claude: ClaudeAccount {
            connected: false,
            hint: None,
            saved_at: None,
        },
        claude_accounts: Vec::new(),
        github: GithubAccount {
            connected: false,
            user: None,
            saved_at: None,
            via: None,
        },
    };
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.cloud_account_read(Ok(account), window, cx)
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn an_organization_without_cloud_runs_here_until_it_has_it(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    open_in(&workspace, "f-web", cx);
    for reason in ["not_enabled", "not_allowed", "unconfigured"] {
        cloud_reads(&workspace, Some(reason), cx);
        assert!(!on_cloud(&workspace, cx), "{reason}: here, with no pick");
        let (folder, default, kept) = workspace.update(cx, |workspace, cx| {
            (
                workspace.code_form.project.clone(),
                workspace.menu_default(cx),
                workspace.groups.groups.runs_here("web"),
            )
        });
        assert_eq!(folder.as_deref(), Some("f-web"), "{reason}: the folder stays");
        assert_eq!(
            default,
            (None, SetDefault::Shown { why: None }),
            "{reason}: no tag, and Set default… stays"
        );
        assert!(!kept, "{reason}: not kept as the person's pick");
        cloud_reads(&workspace, None, cx);
        assert!(on_cloud(&workspace, cx), "{reason}: on again, the default follows");
    }
    // A passing trouble moves nothing.
    cloud_reads(&workspace, Some("degraded"), cx);
    assert!(on_cloud(&workspace, cx));
}

#[gpui_kit::test]
fn the_default_flips_when_nexus_is_back(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "unknown", "unknown", cx);
    // The list's next read cannot reach the Gateway.
    workspace.update(cx, |workspace, cx| workspace.projects_refresh(cx));
    cx.run_until_parked();
    answer(&backend, PROBE_PATH, offline(), cx);
    open_in(&workspace, "f-web", cx);
    assert!(!on_cloud(&workspace, cx), "offline: here meanwhile");
    workspace.read_with(cx, |workspace, cx| {
        let project = workspace.cloud_ui.project.clone().expect("in the project");
        assert_eq!(run_default(workspace, &project, cx), RunDefault::Here(Why::Offline));
        let (place, footer) = workspace.menu_default(cx);
        assert_eq!(place, None, "offline: no tag");
        assert!(
            matches!(footer, SetDefault::Shown { why: Some(why) } if why.contains("reached")),
            "Set default… says why"
        );
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .composer
            .text
            .update(cx, |state, cx| state.set_value("Fix the login".to_string(), window, cx));
        workspace.sync_draft(window, cx);
    });
    // The list reads again: Nexus is back.
    workspace.update(cx, |workspace, cx| workspace.projects_refresh(cx));
    cx.run_until_parked();
    answer(&backend, PROBE_PATH, Ok(seeded()), cx);
    assert!(on_cloud(&workspace, cx), "the default follows while nobody picked");
    // What a frame does first: the draft follows the place. (No draw: a frame wakes the code thread.)
    workspace.update_in(cx, |workspace, window, cx| workspace.sync_draft(window, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.composer.text.read(cx).value().to_string(),
            "Fix the login",
            "what was typed follows the session to the cloud"
        );
    });
    assert_eq!(chip(&workspace, cx).as_deref(), Some("Web App's default"));
}

/// The draft follows the view when the Workspace changes, with no frame and no call to `sync_draft`: a session
/// opened from New session shows its own (empty) draft, and New session's comes back with it.
#[gpui_kit::test]
fn the_draft_follows_the_view_without_a_frame(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "unknown", cx);
    open_in(&workspace, "f-web", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .composer
            .text
            .update(cx, |state, cx| state.set_value("Fix the login".to_string(), window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    let text = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| workspace.composer.text.read(cx).value().to_string())
    };
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.view = View::Code(crate::workspace::code_view::new_code_view("s-draft".into(), window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(text(&workspace, cx), "", "the session shows its own draft");
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.view = View::NewCode;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(text(&workspace, cx), "Fix the login", "New session's draft comes back");
}

#[gpui_kit::test]
fn a_pick_is_kept_only_when_it_changes_the_default(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "unknown", cx);
    // The cloud picked where it is the default already: nothing kept.
    open_in(&workspace, "f-pay", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Cloud, cx);
        workspace.pick_cloud(window, cx);
    });
    workspace.read_with(cx, |workspace, _| {
        assert!(
            !workspace.groups.groups.runs_here("pay"),
            "the same as the default: not kept"
        );
    });
    // "This computer": kept for the project.
    open_in(&workspace, "f-web", cx);
    assert!(on_cloud(&workspace, cx));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Here, cx);
        workspace.run_on(None, window, cx);
    });
    assert!(!on_cloud(&workspace, cx));
    workspace.read_with(cx, |workspace, _| assert!(workspace.groups.groups.runs_here("web")));
    // The next new session there runs here, and says why.
    open_in(&workspace, "f-web", cx);
    assert!(!on_cloud(&workspace, cx), "the kept pick holds");
    workspace.read_with(cx, |workspace, cx| {
        let project = workspace.cloud_ui.project.clone().expect("in the project");
        assert_eq!(run_default(workspace, &project, cx), RunDefault::Here(Why::Kept));
        assert_eq!(
            workspace.menu_default(cx).0,
            Some(DefaultPlace::Here),
            "the tag moves to This computer"
        );
    });
    // The project's row brings the default back, and the kept pick goes.
    workspace.update_in(cx, |workspace, window, cx| workspace.pick_project_default(window, cx));
    cx.run_until_parked();
    assert!(on_cloud(&workspace, cx));
    assert_eq!(project_start(&workspace, cx).as_deref(), Some("web"));
    workspace.read_with(cx, |workspace, _| assert!(!workspace.groups.groups.runs_here("web")));
}

#[gpui_kit::test]
fn a_repository_start_stays_as_it_was_with_projects_on(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    // acme/notes is in no project: Cloud runs the repository alone, through Gateway's sessions.
    open_in(&workspace, "f-notes", cx);
    assert!(!on_cloud(&workspace, cx), "no project: this computer, as before");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Cloud, cx);
        workspace.pick_cloud(window, cx);
    });
    assert!(on_cloud(&workspace, cx));
    assert_eq!(
        project_start(&workspace, cx),
        None,
        "a repository alone never starts from a project"
    );
    // Another repository picked from the menu inside a ready project starts from that repository alone.
    open_in(&workspace, "f-web", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let repo = CloudRepo {
            name: "acme/notes".into(),
            url: "https://github.com/acme/notes".into(),
            private: false,
            pushed_at: None,
        };
        workspace.pick_repo(repo, window, cx);
    });
    assert_eq!(project_start(&workspace, cx), None);
}

/// A project's repository picked on Cloud outside the project's folder starts from the project: the start names it,
/// so its machine knows its project, as one from the project's folder does (#2820). Before, it started from the
/// repository alone, and the machine had no project.
#[gpui_kit::test]
fn a_projects_repository_picked_anywhere_starts_from_its_project(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    open_in(&workspace, "f-notes", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Cloud, cx);
        workspace.pick_cloud(window, cx);
        let repo = CloudRepo {
            name: "acme/web".into(),
            url: "https://github.com/acme/web".into(),
            private: false,
            pushed_at: None,
        };
        workspace.pick_repo(repo, window, cx);
    });
    assert!(on_cloud(&workspace, cx));
    assert_eq!(
        project_start(&workspace, cx).as_deref(),
        Some("web"),
        "acme/web is web's alone"
    );
}

#[gpui_kit::test]
fn local_mode_makes_no_project_start_and_no_project_call(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    workspace.update(cx, |workspace, _| workspace.projects = folders());
    crate::projects_mode::save(&scope("solo", "p1"), Mode::Local).unwrap();
    read(&workspace, account("solo", "p1"), cx);
    answer(&backend, PROBE_PATH, refused(404, "not_found"), cx);
    let from = backend.waiting().len();
    open_in(&workspace, "f-web", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Cloud, cx);
        workspace.pick_cloud(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        project_start(&workspace, cx),
        None,
        "Local mode: a repository start, as before"
    );
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.cloud_ui.project.is_none(), "no Gateway project in Local mode");
        assert!(!workspace.groups.groups.runs_here("web"), "no write");
    });
    let calls: Vec<String> = backend.waiting().into_iter().skip(from).collect();
    assert!(
        calls.iter().all(|path| !path.starts_with(PROBE_PATH)),
        "no /v1/projects call: {calls:?}"
    );
}

#[gpui_kit::test]
fn a_refused_start_comes_back_here_with_the_message(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "unknown", cx);
    open_in(&workspace, "f-web", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .composer
            .text
            .update(cx, |state, cx| state.set_value("Fix the login".to_string(), window, cx));
        let line = crate::cloud::project_start::refusal(&nexus_cloud::Error::Api {
            status: 409,
            code: "github_connection_required".into(),
            message: "raw".into(),
        });
        workspace.project_start_refused("draft-1", None, line, window, cx);
    });
    // What a frame does first: the draft follows the place.
    workspace.update_in(cx, |workspace, window, cx| workspace.sync_draft(window, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert!(!workspace.cloud_ui.on, "this computer");
        assert_eq!(workspace.code_form.project.as_deref(), Some("f-web"), "the folder here");
        assert_eq!(
            workspace.composer.text.read(cx).value().to_string(),
            "Fix the login",
            "the message is kept"
        );
        let note = workspace
            .composer
            .state(cx)
            .note
            .clone()
            .map(|note| note.to_string())
            .unwrap_or_default();
        assert!(note.contains("Connect GitHub"), "{note}");
        assert!(
            !workspace.groups.groups.runs_here("web"),
            "a refusal is not the person's pick"
        );
    });
    // The complete reason wraps above the setup link, even with the sidebar open.
    workspace.update(cx, |_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(560.), gpui_kit::px(760.)));
    for _ in 0..2 {
        draw(cx);
        cx.run_until_parked();
    }
    let link = cx
        .debug_bounds("composer-connect-github")
        .expect("the Connect GitHub link");
    let note = cx.debug_bounds("composer-note-line").unwrap();
    assert!(
        link.top() - note.top() > gpui_kit::px(55.),
        "the reason needs multiple lines at this width: {note:?} {link:?}"
    );
    cx.simulate_click(link.center(), gpui_kit::Modifiers::none());
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(
            matches!(
                workspace.view,
                View::Settings(super::SettingsSection::Page(crate::pages::PageId::Cloud))
            ),
            "Connect GitHub opens Settings › Cloud"
        );
    });
    workspace.update_in(cx, |workspace, window, cx| workspace.open_new_code(window, cx));
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, window, cx| workspace.sync_draft(window, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.composer.text.read(cx).value().to_string(),
            "Fix the login",
            "the restored draft survives the setup link"
        );
    });
}

/// The project's own folder holds all its repositories and is no git checkout, so it has no remote: "This computer"
/// and a refused start still open it, and never offer to clone the project's first repository again.
#[gpui_kit::test]
fn this_computer_opens_the_project_folder_with_no_remote(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    workspace.update(cx, |workspace, _| {
        workspace.projects[0] = folder("f-web", None);
    });
    let here = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            assert!(!workspace.cloud_ui.on, "this computer");
            assert!(workspace.cloud_ui.missing.is_none(), "no offer to clone it again");
            assert_eq!(
                workspace.code_form.project.as_deref(),
                Some("f-web"),
                "the project's folder"
            );
        });
    };
    open_in(&workspace, "f-web", cx);
    assert!(
        on_cloud(&workspace, cx),
        "the cloud default, on the project's first repository"
    );
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Here, cx);
        workspace.run_on(None, window, cx);
    });
    cx.run_until_parked();
    here(&workspace, cx);
    // A refused start comes back to the same folder.
    workspace.update_in(cx, |workspace, window, cx| workspace.pick_project_default(window, cx));
    cx.run_until_parked();
    assert!(on_cloud(&workspace, cx));
    workspace.update_in(cx, |workspace, window, cx| {
        let line = crate::cloud::project_start::refusal(&nexus_cloud::Error::Api {
            status: 409,
            code: "github_connection_required".into(),
            message: "raw".into(),
        });
        workspace.project_start_refused("draft-1", None, line, window, cx);
    });
    cx.run_until_parked();
    here(&workspace, cx);
}

/// The where line's project chip, as New session draws it.
fn project_chip(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |workspace, cx| workspace.where_project_label(false, cx).to_string())
}

/// A session Gateway starts from a project names the project, not the repository it opens on. A repository picked
/// alone names the repository, and this computer names the folder.
#[gpui_kit::test]
fn the_project_chip_names_the_project_a_session_starts_from(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    open_in(&workspace, "f-web", cx);
    assert_eq!(project_start(&workspace, cx).as_deref(), Some("web"));
    assert_eq!(project_chip(&workspace, cx), "Web App", "the project, not acme/web");
    workspace.update_in(cx, |workspace, window, cx| {
        let repo = CloudRepo {
            name: "acme/notes".into(),
            url: "https://github.com/acme/notes".into(),
            private: false,
            pushed_at: None,
        };
        workspace.pick_repo(repo, window, cx);
    });
    assert_eq!(project_start(&workspace, cx), None);
    assert_eq!(
        project_chip(&workspace, cx),
        "acme/notes",
        "a repository alone names itself"
    );
    open_in(&workspace, "f-web", cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_picked(crate::project_groups::RunAt::Here, cx);
        workspace.run_on(None, window, cx);
    });
    assert_eq!(project_chip(&workspace, cx), "f-web", "this computer: the folder");
}

/// The project's "+" with no copy here opens New session in the project, on its first repository: the chip names the
/// project, not that repository.
#[gpui_kit::test]
fn the_plus_with_no_copy_here_names_the_project(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway(&workspace, &backend, "acme", cx);
    answer(&backend, &setup("web"), Ok(status("ok")), cx);
    answer(&backend, &setup("pay"), Ok(status("ok")), cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let lead = workspace
            .gateway_view(cx)
            .expect("Gateway mode")
            .leads()
            .into_iter()
            .find(|lead| lead.name == "Web App")
            .expect("Web App's group");
        workspace.open_new_in_gateway(&lead, None, window, cx);
    });
    cx.run_until_parked();
    assert!(on_cloud(&workspace, cx), "the project's cloud default");
    workspace.read_with(cx, |workspace, _| {
        let repo = workspace.cloud_ui.repo.as_ref().map(|repo| repo.name.clone());
        assert_eq!(repo.as_deref(), Some("acme/web"), "it opens on the first repository");
    });
    assert_eq!(project_start(&workspace, cx).as_deref(), Some("web"));
    assert_eq!(project_chip(&workspace, cx), "Web App");
}

/// The project's "+" after a New session with No project on Cloud, on another repository: the chip names the project,
/// as the where line draws it, and the session opens on the project's repository.
#[gpui_kit::test]
fn the_plus_after_no_project_names_the_project(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway(&workspace, &backend, "acme", cx);
    answer(&backend, &setup("web"), Ok(status("ok")), cx);
    answer(&backend, &setup("pay"), Ok(status("ok")), cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_new_code(window, cx);
        workspace.code_form.plain = true;
        workspace.cloud_ui.on = true;
        workspace.cloud_ui.repo = Some(CloudRepo {
            name: "acme/notes".into(),
            url: "https://github.com/acme/notes".into(),
            private: false,
            pushed_at: None,
        });
    });
    workspace.update_in(cx, |workspace, window, cx| {
        let lead = workspace
            .gateway_view(cx)
            .expect("Gateway mode")
            .leads()
            .into_iter()
            .find(|lead| lead.name == "Web App")
            .expect("Web App's group");
        workspace.open_new_in_gateway(&lead, None, window, cx);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        assert!(!workspace.code_form.plain, "the project's session has a project");
        let label = workspace.where_project_label(workspace.code_form.plain, cx);
        assert_eq!(label.to_string(), "Web App", "not No project");
        let repo = workspace.cloud_ui.repo.as_ref().map(|repo| repo.name.clone());
        assert_eq!(
            repo.as_deref(),
            Some("acme/web"),
            "the project's repository, not the last one"
        );
    });
    assert_eq!(project_start(&workspace, cx).as_deref(), Some("web"));
}

#[gpui_kit::test]
fn a_project_session_shows_in_its_project_and_is_not_local(cx: &mut TestAppContext) {
    // A fixed agent catalog: New session reads none from the code thread.
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    // acme/shared-ui is in both projects: by its repository the machine has no group.
    let mut machine = folder("cloud-1", Some("https://github.com/acme/shared-ui"));
    machine.machine = Some("cm_1".into());
    machine.sessions = vec![super::session_keys::tests::session("th_1")];
    workspace.update(cx, |workspace, _| workspace.projects.push(machine.clone()));
    workspace.read_with(cx, |workspace, cx| {
        let view = workspace.gateway_view(cx).expect("Gateway mode");
        assert_eq!(view.owner(&machine), None, "two projects list its repository");
    });
    // Started from Payments API here: placed by the project.
    workspace.update(cx, |workspace, _| {
        workspace.groups.groups.set_gateway_machine("cm_1", "pay");
    });
    workspace.read_with(cx, |workspace, cx| {
        let view = workspace.gateway_view(cx).expect("Gateway mode");
        assert_eq!(view.owner(&machine).as_deref(), Some("pay"));
        assert_eq!(
            view.session_here("th_1"),
            Some(false),
            "no \"local\" tag on a cloud session"
        );
    });
}

/// A project start that is not over yet: in Payments API, on machine `machine`, failed as `failed` says.
fn project_start_on(machine: &str, failed: Option<&str>) -> super::cloud_starts::Starting {
    let saved = json!({"project": "pay", "session": format!("cs_{machine}"), "machine": machine});
    let run = crate::cloud::project_start::ProjectRun::restored(serde_json::from_value(saved).unwrap());
    let new = crate::code_run::NewSession {
        review: None,
        base: None,
        project_id: String::new(),
        agent: nexus_workbench::event::SessionAgent::Codex,
        model: None,
        permission_mode: "default".into(),
        effort: None,
        via: nexus_workbench::event::Via::Subscription,
        provider: None,
        worktree: false,
        text: "Fix the login".into(),
        attachments: Default::default(),
    };
    super::cloud_starts::Starting {
        draft: format!("draft-{machine}"),
        start: crate::cloud::CloudStart {
            request_id: machine.into(),
            repo: "https://github.com/acme/shared-ui".into(),
            new,
            waiting: Default::default(),
            run,
            memory: None,
            account: None,
        },
        home: None,
        since: std::time::Instant::now(),
        failed: failed.map(Into::into),
    }
}

/// A project start's sessions show in the project while the start is not over: one that runs while its start waits
/// for the agent's sign-in, one whose start failed (its row keeps Start again and Delete), and one whose turn failed.
/// Before, only a start that succeeded placed its machine, so each of them had a group of its own under "On this
/// computer", with the project's name.
#[gpui_kit::test]
fn a_project_start_s_sessions_show_in_the_project_before_it_succeeds(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    // acme/shared-ui is in both projects: by its repository no machine has a group.
    let machine = |id: &str, status| {
        let mut machine = folder(&format!("cloud-{id}"), Some("https://github.com/acme/shared-ui"));
        machine.machine = Some(id.into());
        let mut session = super::session_keys::tests::session(&format!("th_{id}"));
        session.activity.status = status;
        machine.sessions = vec![session];
        machine
    };
    use nexus_workbench::event::ThreadStatus;
    let machines = [
        machine("cm_signs_in", ThreadStatus::Running),
        machine("cm_failed", ThreadStatus::Idle),
        machine("cm_turn", ThreadStatus::Error),
    ];
    workspace.update(cx, |workspace, cx| {
        workspace.projects.extend(machines.iter().cloned());
        let starts = &mut workspace.cloud_ui.starts;
        starts.add(project_start_on("cm_signs_in", None));
        starts.add(project_start_on(
            "cm_failed",
            Some("The ChatGPT code expired. Start the session again."),
        ));
        starts.add(project_start_on("cm_turn", None));
        workspace.machines_changed(cx);
    });
    workspace.read_with(cx, |workspace, cx| {
        let view = workspace.gateway_view(cx).expect("Gateway mode");
        for machine in &machines {
            assert_eq!(
                view.owner(machine).as_deref(),
                Some("pay"),
                "{} shows in its project",
                machine.id
            );
        }
        let leads = view.leads();
        let listed = machines
            .iter()
            .map(|machine| (machine, machine.sessions.iter().collect()))
            .collect();
        let (groups, rest) = view.groups(&leads, listed);
        assert!(rest.is_empty(), "no group of its own under \"On this computer\"");
        let pay = groups.iter().find(|group| group.lead.id == "gw:pay").unwrap();
        let rows: Vec<&str> = pay.sessions.iter().map(|session| session.id.as_str()).collect();
        for id in ["th_cm_signs_in", "th_cm_failed", "th_cm_turn"] {
            assert!(rows.contains(&id), "{id} keeps its row: {rows:?}");
        }
    });
}

/// A folder set up on a server (design `pag_CAq2QUD3PExg`) is the project's own copy there, though it has no remote:
/// New session finds it on that server, and only there. Another checkout of the project's repository on the server
/// shows in the group but is not its copy.
#[gpui_kit::test]
fn a_folder_linked_on_a_server_is_the_project_s_own_copy_there(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    let mut own = folder("p_lab", None);
    own.machine = Some("devbox".into());
    let mut other = folder("p_pay", Some("https://github.com/acme/payments"));
    other.machine = Some("devbox".into());
    workspace.update(cx, |workspace, _| {
        workspace.projects.extend([own.clone(), other.clone()]);
        workspace
            .groups
            .groups
            .replace_gateway_server_link("devbox", "p_lab", "pay");
    });
    workspace.update(cx, |workspace, cx| {
        let view = workspace.gateway_view(cx).expect("Gateway mode");
        assert_eq!(view.owner(&own).as_deref(), Some("pay"));
        assert!(view.own_copy(&own, "pay"));
        assert_eq!(view.owner(&other).as_deref(), Some("pay"), "by its repository");
        assert!(!view.own_copy(&other, "pay"), "another checkout is not the copy");
        let local = workspace.projects.iter().find(|p| p.id == "f-pay").cloned().unwrap();
        assert!(view.own_copy(&local, "pay"), "this computer's copy stays its own");
        workspace.cloud_ui.project = view.in_project(None, Some("pay"));
        assert_eq!(
            workspace.own_copy_on(Some("devbox"), None, cx).as_deref(),
            Some("p_lab")
        );
        assert_eq!(workspace.own_copy_on(Some("gpu-box"), None, cx), None);
        assert_eq!(workspace.own_copy_on(None, None, cx).as_deref(), Some("f-pay"));
    });
}

/// Picking a server in Runs on for a Gateway project: its own copy there opens at once; a server where it isn't set
/// up opens the project's set-up for that server, not for this computer, nor the one-repository dialog.
#[gpui_kit::test]
fn a_server_picked_for_a_gateway_project_opens_its_copy_there_or_its_set_up_there(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    let mut own = folder("p_lab", None);
    own.machine = Some("devbox".into());
    workspace.update(cx, |workspace, _| {
        workspace.projects.push(own);
        workspace
            .groups
            .groups
            .replace_gateway_server_link("devbox", "p_lab", "pay");
    });
    let enter = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_new_code(window, cx);
            workspace.cloud_ui.on = false;
            workspace.cloud_ui.project = workspace
                .gateway_view(cx)
                .and_then(|view| view.in_project(None, Some("pay")));
        });
    };
    enter(&workspace, cx);
    workspace.update_in(cx, |workspace, window, cx| workspace.run_on(Some("devbox"), window, cx));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.code_form.project.as_deref(), Some("p_lab"));
        assert!(workspace.groups.clone_here.is_none());
    });
    enter(&workspace, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_on(Some("gpu-box"), window, cx)
    });
    // Board N2 first: the whole project, set up there.
    let n2 = workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.groups.clone_here.is_none(), "nothing clones before a choice");
        let view = workspace.cloud_ui.missing_view().expect("N2 opens").clone();
        let set_up = view
            .read(cx)
            .set_up_on()
            .cloned()
            .expect("for the project, not one repository");
        assert_eq!(set_up.project, "pay");
        assert_eq!(view.read(cx).on(), Some("gpu-box"));
        view
    });
    n2.update(cx, |_, cx| cx.emit(super::missing_view::MissingEvent::SetUp));
    workspace.read_with(cx, |workspace, cx| {
        let here = workspace.groups.clone_here.as_ref().expect("the set-up opens");
        let dialog = here.dialog.read(cx);
        assert_eq!(dialog.project_id, "pay");
        assert_eq!(dialog.server.as_ref().map(|server| server.id.as_str()), Some("gpu-box"));
        assert!(
            here.from_new_session && dialog.session_waits,
            "the message waits for it"
        );
        assert!(workspace.cloud_ui.missing.is_none(), "N2 closes");
    });
}

#[gpui_kit::test]
fn new_sessions_set_to_run_on_a_server_open_in_its_copy_there(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, backend, cx) = window(cx);
    gateway_ready(&workspace, &backend, "ok", "ok", cx);
    let mut own = folder("p_lab", None);
    own.machine = Some("devbox".into());
    own.sessions = vec![super::session_keys::tests::session("th_srv")];
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.projects.push(own);
        let groups = &mut workspace.groups.groups;
        groups.replace_gateway_server_link("devbox", "p_lab", "pay");
        groups.set_run_at("pay", crate::project_groups::RunAt::Server("devbox".into()));
        workspace.open_new_code(window, cx);
        let project = workspace
            .gateway_view(cx)
            .and_then(|view| view.in_project(None, Some("pay")));
        workspace.enter_project(project, window, cx);
    });
    workspace.update(cx, |workspace, cx| {
        assert_eq!(workspace.code_form.project.as_deref(), Some("p_lab"));
        assert!(!workspace.cloud_ui.on);
        assert_eq!(
            workspace.menu_default(cx).0,
            Some(DefaultPlace::Server("devbox".into())),
            "Runs on tags the server"
        );
        let view = workspace.gateway_view(cx).expect("Gateway mode");
        assert_eq!(view.session_machine("th_srv"), Some("devbox"), "its row says On devbox");
    });
}
