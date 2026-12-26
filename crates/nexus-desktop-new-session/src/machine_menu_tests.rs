// Not `super::*`: that brings GPUI's `test` macro in over the standard one.
use super::{DefaultPlace, MachineMenu, MachinePick, RunningRow, ServerRow, SetDefault, render_machine_menu};
use crate::test_host::FakeHost;
use core::prelude::v1::test;
use gpui_kit::prelude::*;
use gpui_kit::*;

fn server(id: &str) -> ServerRow {
    ServerRow {
        id: id.into(),
        name: format!("{id} box"),
        hint: "Online · me@box".into(),
        set_up: false,
    }
}

#[test]
fn a_server_row_says_default_before_set_up() {
    let not_set_up = ServerRow {
        set_up: true,
        ..server("s1")
    };
    let menu = MachineMenu::default();
    assert_eq!(menu.server_tag(&not_set_up).as_deref(), Some("Set up…"));
    assert_eq!(menu.server_tag(&server("s1")), None);
    let tagged = MachineMenu {
        default: Some(DefaultPlace::Server("s1".into())),
        ..MachineMenu::default()
    };
    assert_eq!(tagged.server_tag(&not_set_up).as_deref(), Some("Default"));
}

fn menu() -> MachineMenu {
    MachineMenu {
        servers: vec![server("s1"), server("s2")],
        running: vec![RunningRow {
            machine: "cm_1".into(),
            session: "Report the hostname".into(),
        }],
        ..MachineMenu::default()
    }
}

fn shows(cloud_closed: Option<&'static str>) -> FakeHost {
    FakeHost::showing(if cloud_closed.is_some() { closed } else { open })
}

fn open(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    render_machine_menu(host, &menu(), FakeHost::palette(), cx)
}

fn closed(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    let menu = MachineMenu {
        cloud_closed: Some("Cloud machines are paused"),
        set_default: SetDefault::Shown { why: None },
        ..menu()
    };
    render_machine_menu(host, &menu, FakeHost::palette(), cx)
}

/// In a Gateway project that can't reach Nexus: Set default… with why under it.
fn in_project_offline(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    let menu = MachineMenu {
        set_default: SetDefault::Shown {
            why: Some("Nexus can't be reached".into()),
        },
        ..menu()
    };
    render_machine_menu(host, &menu, FakeHost::palette(), cx)
}

#[gpui_kit::test]
fn each_row_asks_the_host_for_its_pick(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| FakeHost::showing(in_project_offline));
    for (selector, pick) in [
        ("launch-machine-here", MachinePick::Here),
        ("launch-machine-cloud", MachinePick::Cloud),
        ("launch-machine-s2", MachinePick::Server("s2".into())),
        ("launch-running-cm_1", MachinePick::Running("cm_1".into())),
        ("launch-add-server", MachinePick::AddServer),
        ("launch-set-default", MachinePick::SetDefault),
    ] {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
            .center();
        cx.simulate_click(row, Modifiers::none());
        view.read_with(cx, |host, _| assert_eq!(host.machine_picks.last(), Some(&pick)));
    }
    assert!(
        cx.debug_bounds("launch-set-default-why").is_some(),
        "why the default can't apply shows under the footer"
    );
}

#[gpui_kit::test]
fn no_project_has_no_set_default(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|_, _| shows(None));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("launch-add-server").is_some());
    assert!(cx.debug_bounds("launch-set-default").is_none(), "no default to set");
}

#[gpui_kit::test]
fn closed_cloud_is_drawn_inert_with_why_and_keeps_set_default(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| shows(Some("paused")));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("launch-machine-cloud").is_none());
    assert!(
        cx.debug_bounds("launch-machine-cloud-reason").is_some(),
        "the reason shows"
    );
    let row = cx
        .debug_bounds("launch-machine-cloud-off")
        .expect("the muted row")
        .center();
    cx.simulate_click(row, Modifiers::none());
    view.read_with(cx, |host, _| assert!(host.machine_picks.is_empty(), "no pick"));
    let button = cx
        .debug_bounds("launch-set-default")
        .expect("Set default… stays with Cloud off")
        .center();
    cx.simulate_click(button, Modifiers::none());
    view.read_with(cx, |host, _| {
        assert_eq!(host.machine_picks.last(), Some(&MachinePick::SetDefault))
    });
}
