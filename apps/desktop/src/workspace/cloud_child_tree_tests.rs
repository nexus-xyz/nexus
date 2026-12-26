//! A local session with one local and one cloud child, drawn by the real workspace. The cloud child sits in its
//! parent's tree as the local one does, with no cloud mark (cloud is not a badge in a tree), and with the moon while its
//! machine sleeps. The session view's agent tree lists both children, the cloud one as Asleep.
use core::prelude::v1::test;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::cloud::CloudState;
use crate::code::CodeProject;
use crate::code::cloud_children::{adopt, tests};
use crate::workspace::agents_tool::AgentsTool;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::navigation::test_backend::BackendProbe;
use crate::workspace::{Auth, View, Workspace};

fn project(id: &str, machine: Option<&str>, sessions: Vec<crate::code::CodeSession>) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: None,
        pinned: false,
        remotes: Vec::new(),
        sessions,
        machine: machine.map(str::to_string),
        added_at: 0,
        empty_workspace: false,
    }
}

/// The lead and its local child on this computer; its cloud child read from machine `cm_1`, which sleeps now.
fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = Auth::SignedIn;
        let machines = vec![tests::machine("cm_1", "cs_1", CloudState::Sleeping)];
        let mut projects = vec![
            project(
                "project",
                None,
                vec![
                    tests::session("lead", "project", None),
                    tests::session("local", "project", Some("lead")),
                ],
            ),
            project(
                "machine-project",
                Some("cm_1"),
                vec![tests::session("cloud", "machine-project", None)],
            ),
        ];
        adopt(&mut projects, &[tests::child("cs_1", "lead")], &machines);
        workspace.projects = projects;
        workspace.set_cloud_machines(machines);
        workspace.side.fixture_session("lead");
        workspace.side.agents = Some(AgentsTool::resting("lead".into(), cx));
        crate::project_commands::saved("project", Vec::new(), cx);
        let mut view = crate::workspace::code_view::new_code_view("lead".into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (workspace, cx)
}

#[gpui_kit::test]
fn a_local_parent_shows_its_local_and_its_cloud_child_in_one_tree(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let title = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
    };
    let (lead, local, cloud) = (
        title(cx, "code-lead-title"),
        title(cx, "code-local-title"),
        title(cx, "code-cloud-title"),
    );
    assert!(
        local.origin.x > lead.origin.x,
        "the local child sits in its lead's tree"
    );
    assert_eq!(
        cloud.origin.x, local.origin.x,
        "the cloud child sits beside the local one"
    );
    assert!(cloud.origin.y > local.origin.y, "after it, by start");
    assert!(
        cx.debug_bounds("project-machine-project").is_none(),
        "no cloud project of its own"
    );
    assert!(cx.debug_bounds("cloud-glyph").is_none(), "no cloud badge in the tree");
    assert!(
        cx.debug_bounds("cloud-asleep-cm_1").is_some(),
        "the moon while its machine sleeps"
    );

    let children = workspace.read_with(cx, |workspace, _| workspace.outside_children("lead"));
    assert_eq!(children.len(), 1, "only the cloud child is outside this computer");
    assert_eq!((children[0].id.as_str(), children[0].asleep), ("cloud", true));
}

/// The workspace's sidebar read of this computer's projects, on `backend`.
fn sidebar_window<'a>(
    cx: &'a mut TestAppContext,
    backend: &BackendProbe,
    auth: Auth,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let backend = backend.clone();
    cx.add_window_view(|window, cx| {
        let (_, events) = futures::channel::mpsc::unbounded();
        let (_, arrivals) = futures::channel::mpsc::unbounded();
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(backend.clone()),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = auth;
        workspace.code_scope = Some(format!("{}|org-a", backend.url));
        workspace
    })
}

/// Gateway's answer to `GET /v1/sessions`: one session of a cloud machine, started by nobody.
fn one_session() -> serde_json::Value {
    serde_json::json!({ "sessions": [{ "id": tests::id(1), "threadId": "t_cloud", "state": "running", "depth": 0 }] })
}

/// The sidebar's list of sessions does not wait for Gateway's tree, and files it when it lands.
#[gpui_kit::test]
fn a_sessions_tree_that_is_late_does_not_hold_the_list_and_files_when_it_lands(cx: &mut TestAppContext) {
    let backend = BackendProbe::new();
    backend.hold_read(nexus_client::agent_routes::CLOUD_SESSIONS);
    let (workspace, cx) = sidebar_window(cx, &backend, Auth::SignedIn);
    cx.run_until_parked();
    workspace.update(cx, |workspace, cx| workspace.refresh_code_overview(cx));
    cx.run_until_parked();
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.code_list.loaded),
        "this computer's rows land while Gateway's sessions are still out"
    );
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.code_state.gateway_tree.rows().is_empty()),
        "and their tree has none of them yet"
    );

    backend.release_hold(nexus_client::agent_routes::CLOUD_SESSIONS, one_session());
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.code_state.gateway_tree.rows().len()),
        1,
        "the tree files them when it answers"
    );
}

/// Gateway lists the session before the machine. The first machine list must route its thread
/// without another session read or a connection to the sleeping host.
#[gpui_kit::test]
fn a_late_machine_learns_its_thread_from_the_first_session_list(cx: &mut TestAppContext) {
    use nexus_cloud::desktop::{Cloud, CloudEnv, Options};
    use nexus_desktop_core::settings::{CloudSetting, MachineSetting, Settings};
    use std::sync::{Arc, Mutex};

    struct Device {
        machines: std::sync::Weak<crate::machines::Machines>,
        settings: Mutex<Settings>,
        client: nexus_client::Client,
    }

    impl CloudEnv for Device {
        fn settings(&self) -> Settings {
            self.settings.lock().expect("settings").clone()
        }

        fn update_settings(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<(), String> {
            change(&mut self.settings.lock().expect("settings"));
            Ok(())
        }

        fn emit(&self, event: &str, payload: serde_json::Value) {
            self.machines
                .upgrade()
                .expect("registry")
                .cloud_event(event, &payload, &self.settings());
        }

        fn gateway(&self) -> Option<nexus_client::Client> {
            Some(self.client.clone())
        }

        fn vault(&self) -> nexus_desktop_core::secrets::Vault {
            nexus_desktop_core::secrets::Vault::Memory(Default::default())
        }

        fn sink(&self, _: &str) -> Arc<dyn nexus_remote::machine::Sink> {
            unreachable!("the machine stays asleep")
        }

        fn source(&self) -> nexus_remote::install::Source {
            unreachable!("no host install")
        }

        fn fetch(&self) -> Option<nexus_remote::install::Fetch> {
            None
        }

        fn data_dir(&self) -> std::path::PathBuf {
            unreachable!("settings stay in memory")
        }
    }

    let backend = BackendProbe::new();
    backend.hold_read(nexus_client::agent_routes::CLOUD_SESSIONS);
    let (workspace, cx) = sidebar_window(cx, &backend, Auth::SignedIn);
    cx.run_until_parked();
    let machines = workspace.read_with(cx, |workspace, _| workspace.machine_source.clone());
    let device = Arc::new(Device {
        machines: Arc::downgrade(&machines),
        settings: Mutex::default(),
        client: nexus_client::Client::new(nexus_client::ClientOptions::new(&backend.url)),
    });
    {
        let runtime = crate::code_run::runtime();
        let _inside = runtime.enter();
        machines.set_cloud(Cloud::new(device.clone(), Options::default()));
    }
    workspace.update(cx, |workspace, cx| workspace.refresh_code_overview(cx));
    cx.run_until_parked();
    backend.release_hold(nexus_client::agent_routes::CLOUD_SESSIONS, one_session());
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace.code_state.gateway_tree.rows().len()),
        1
    );
    device
        .update_settings(&mut |settings| {
            settings.machines.push(MachineSetting {
                id: "cm_1".into(),
                name: "Cloud".into(),
                kind: "cloud".into(),
                ssh: String::new(),
                cloud: Some(CloudSetting {
                    session_id: Some(tests::id(1)),
                    state: CloudState::Sleeping,
                    ..Default::default()
                }),
            });
        })
        .expect("list the machine");
    // The subscription can receive a machine status and the list in the same batch.
    device.emit("cloud:state", serde_json::json!({"machine": "cm_1"}));
    device.emit("cloud:machines", serde_json::json!({"added": ["cm_1"], "removed": []}));
    cx.run_until_parked();
    assert_eq!(machines.machine_of("t_cloud").as_deref(), Some("cm_1"));
}

/// A window with no account reads nothing, and keeps the window for the read it could not make.
#[gpui_kit::test]
fn a_window_with_no_account_keeps_the_read_window_it_did_not_use(cx: &mut TestAppContext) {
    let backend = BackendProbe::new();
    let (workspace, cx) = sidebar_window(cx, &backend, Auth::SignedOut { error: None });
    cx.run_until_parked();
    workspace.update(cx, |workspace, cx| workspace.refresh_code_overview(cx));
    cx.run_until_parked();
    let sent = backend.sent.lock().expect("fixture calls").clone();
    assert!(
        sent.iter()
            .all(|(_, path, _)| path != nexus_client::agent_routes::CLOUD_SESSIONS),
        "a signed-out window reads no sessions"
    );
    assert!(
        workspace.update(cx, |workspace, _| workspace
            .code_state
            .gateway_tree
            .due(std::time::Instant::now(), None)),
        "and the first read it can make is due at once"
    );
}
