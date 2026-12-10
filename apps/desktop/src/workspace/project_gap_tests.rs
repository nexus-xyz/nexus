//! The space between project groups: none. Projects stack like rows, open or folded.
use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext};

use crate::code::CodeProject;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::session_keys::tests::session;
use crate::workspace::{Auth, View, Workspace};

fn project(id: &str) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: None,
        pinned: false,
        remotes: Vec::new(),
        sessions: vec![session(&format!("{id}-session"))],
        machine: None,
        added_at: 0,
        empty_workspace: false,
    }
}

/// Projects `a`, `b`, `c` and `d`, each with one session; the ones in `folded` folded.
fn fixture<'a>(folded: &[&str], cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let folded: Vec<String> = folded.iter().map(|id| id.to_string()).collect();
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
        workspace.view = View::Chat;
        workspace.projects = ["a", "b", "c", "d"].into_iter().map(project).collect();
        workspace
            .sidebar
            .edit(cx, |sidebar, _| sidebar.folded_projects.extend(folded));
        workspace
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (workspace, cx)
}

fn head(id: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(format!("project-{id}").leak())
        .unwrap_or_else(|| panic!("project {id}'s head is drawn"))
}

/// The space from the end of `above` (its head, and its one session row when `open`) to the top of `below`'s head.
fn space(above: &str, open: bool, below: &str, cx: &mut VisualTestContext) -> f32 {
    let rows = if open { crate::workspace::sidebar::ROW } else { 0. };
    f32::from(head(below, cx).top() - head(above, cx).bottom()) - rows
}

#[gpui_kit::test]
fn folded_projects_stack_like_rows(cx: &mut TestAppContext) {
    let (_, cx) = fixture(&["a", "b", "c", "d"], cx);
    for (above, below) in [("a", "b"), ("b", "c"), ("c", "d")] {
        assert_eq!(space(above, false, below, cx), 0., "folded {above} and {below} touch");
    }
}

#[gpui_kit::test]
fn an_open_project_keeps_no_space_from_its_neighbours(cx: &mut TestAppContext) {
    // a folded, b and c open, d folded: opening b and c adds only their session rows.
    let (_, cx) = fixture(&["a", "d"], cx);
    assert_eq!(space("a", false, "b", cx), 0., "the open b sits right under a");
    assert_eq!(
        space("b", true, "c", cx),
        0.,
        "c sits right under the open b's sessions"
    );
    assert_eq!(
        space("c", true, "d", cx),
        0.,
        "d sits right under the open c's sessions"
    );
}
