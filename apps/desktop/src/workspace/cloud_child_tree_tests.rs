//! A local session with one local and one cloud child, drawn by the real workspace. The cloud child sits in its
//! parent's tree as the local one does, with no cloud mark (cloud is not a badge in a tree), and with the moon while its
//! machine sleeps. The session view's agent tree lists both children, the cloud one as Asleep.
use core::prelude::v1::test;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::cloud::CloudState;
use crate::code::CodeProject;
use crate::code::cloud_children::{adopt, tests};
use crate::workspace::agents_tool::AgentsTool;
use crate::workspace::code_view::CodeView;
use crate::workspace::machine_source::MachineSource;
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
        workspace.cloud_machines = machines;
        workspace.side.fixture_session("lead");
        workspace.side.agents = Some(AgentsTool::resting("lead".into(), cx));
        crate::project_commands::saved("project", Vec::new(), cx);
        let mut view = CodeView::new("lead".into(), window, cx);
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
