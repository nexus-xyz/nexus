//! Project settings › Servers as the window reads it (`project_settings_servers.rs`): each server's reach, and the
//! project's copy on the picked one before it is set up, once linked and once unlinked.
#[path = "project_writes_harness.rs"]
mod harness;
#[path = "team_sessions/test_backend.rs"]
mod test_backend;

use gpui_kit::TestAppContext;
use nexus_remote::machine::Status;
use nexus_workbench::api::HostInfo;

use super::project_settings_servers::{Copy, Reach, ServerPill, Servers, picked, reach, tilde};
use harness::*;

fn connected(org: Option<&str>) -> Status {
    Status::Connected {
        host: HostInfo {
            version: "1.0.0".into(),
            protocol: 1,
            machine: "box".into(),
            org: org.map(String::from),
            features: Vec::new(),
        },
        update: None,
    }
}

#[test]
fn a_server_takes_a_set_up_only_once_connected_and_signed_in() {
    assert_eq!(reach(&connected(Some("acme"))), Reach::Ready);
    assert_eq!(reach(&connected(None)), Reach::SignIn);
    assert_eq!(reach(&Status::Connecting { attempt: 1 }), Reach::Connecting);
    let Reach::CantConnect(why) = reach(&Status::Unreachable {
        error: "ssh: Could not resolve hostname gpu-box".into(),
        retry_in_secs: 0,
    }) else {
        panic!("can't connect");
    };
    assert!(why.starts_with("No server by that name"), "{why}");
}

#[test]
fn a_path_in_the_server_s_home_reads_from_tilde() {
    assert_eq!(tilde("/home/me/nexus-lab"), "~/nexus-lab");
    assert_eq!(tilde("/home/me"), "~");
    assert_eq!(tilde("/root/code/web"), "~/code/web");
    assert_eq!(tilde("/rootless/web"), "/rootless/web");
    assert_eq!(tilde("/srv/nexus-lab"), "/srv/nexus-lab");
}

#[test]
fn the_tab_shows_the_server_picked_while_it_is_listed_else_the_first() {
    let pill = |id: &str| ServerPill {
        id: id.into(),
        name: id.into(),
        reach: Reach::Ready,
    };
    let servers = [pill("devbox"), pill("gpu-box")];
    assert_eq!(
        picked(&servers, Some("gpu-box")).map(|s| s.id.as_str()),
        Some("gpu-box")
    );
    assert_eq!(picked(&servers, Some("gone")).map(|s| s.id.as_str()), Some("devbox"));
    assert_eq!(picked(&[], None), None);
}

/// Set up names the folder there; a linked folder is the project's copy on that server only; Unlink forgets the link
/// and keeps the server's project.
#[gpui_kit::test]
fn a_server_s_copy_is_none_then_linked_then_unlinked(cx: &mut TestAppContext) {
    let (workspace, backend, cx) = fixture(cx);
    workspace.update(cx, |workspace, _| {
        let server = |id: &str, status| crate::machines::ServerView {
            id: id.into(),
            name: id.into(),
            ssh: format!("me@{id}"),
            status,
            busy: 0,
        };
        workspace.servers = vec![
            server("devbox", connected(Some("acme"))),
            server(
                "gpu-box",
                Status::Unreachable {
                    error: "connection timed out".into(),
                    retry_in_secs: 0,
                },
            ),
        ];
        workspace.projects.push(crate::code::CodeProject {
            machine: Some("devbox".into()),
            ..folder("p_lab", None)
        });
    });
    gateway(&workspace, &backend, "acme", cx);
    let copy = |want: Option<&str>, cx: &mut gpui_kit::VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| Servers::of(workspace, "pay", want, cx).picked)
    };
    let (server, none) = copy(None, cx).expect("devbox first");
    assert_eq!(server.id, "devbox");
    let Copy::None { clone_to } = none else {
        panic!("not set up there yet");
    };
    assert!(clone_to.starts_with("devbox:~/"), "{clone_to}");
    let (gpu, _) = copy(Some("gpu-box"), cx).expect("listed");
    assert!(matches!(gpu.reach, Reach::CantConnect(_)));

    workspace.update(cx, |workspace, cx| {
        Servers::link(workspace, "pay", "devbox", "p_lab".into(), cx)
    });
    let Some((_, Copy::Linked(linked))) = copy(None, cx) else {
        panic!("linked");
    };
    assert_eq!(linked.project, "p_lab");
    assert!(
        matches!(copy(Some("gpu-box"), cx), Some((_, Copy::None { .. }))),
        "the link is devbox's only"
    );

    workspace.update(cx, |workspace, cx| Servers::unlink(workspace, "pay", "devbox", cx));
    assert!(matches!(copy(None, cx), Some((_, Copy::None { .. }))));
    workspace.read_with(cx, |workspace, _| {
        assert!(
            workspace.projects.iter().any(|project| project.id == "p_lab"),
            "the server's project stays"
        );
    });
}
