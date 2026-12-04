use nexus_workbench::event::SessionAgent;
use nexus_workbench::linked::cloud::CloudChild;

use super::adopt;
use crate::code::{CodeProject, CodeSession};
use crate::machines::CloudView;

pub(crate) fn session(id: &str, project: &str, parent: Option<&str>) -> CodeSession {
    CodeSession::of(
        serde_json::from_value(serde_json::json!({
            "id": id, "projectId": project, "title": id, "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 0, "updatedAt": 1, "archived": false,
            "parentThreadId": parent,
        }))
        .expect("thread"),
    )
}

fn project(id: &str, machine: Option<&str>, mut sessions: Vec<CodeSession>) -> CodeProject {
    for session in &mut sessions {
        session.machine = machine.map(str::to_string);
    }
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

pub(crate) fn child(id: &str, parent: &str) -> CloudChild {
    CloudChild {
        id: id.into(),
        parent_id: parent.into(),
        key: id.into(),
        title: format!("{id} work"),
        agent: SessionAgent::Codex,
        model: None,
        repo: Some("acme/site".into()),
        depth: 1,
        created_at: 7,
        delivered_seq: 0,
        delivered_end: false,
    }
}

pub(crate) fn machine(id: &str, session: &str, state: crate::cloud::CloudState) -> CloudView {
    CloudView {
        id: id.into(),
        name: id.into(),
        info: crate::cloud::CloudInfo {
            provider: "nexus".into(),
            size: "small".into(),
            state,
            error: None,
            sleeping_since: None,
            session_id: Some(session.into()),
            title: None,
            queued_until: None,
            stop_reason: None,
            repo: None,
        },
        status: nexus_remote::machine::Status::Closed,
        progress: None,
        read: true,
    }
}

fn rows(projects: &[CodeProject]) -> Vec<(String, String, Option<String>, Option<String>)> {
    projects
        .iter()
        .flat_map(|project| &project.sessions)
        .map(|s| (s.id.clone(), s.project_id.clone(), s.parent.clone(), s.machine.clone()))
        .collect()
}

#[test]
fn a_read_cloud_child_leaves_its_machine_project_for_its_parents_tree() {
    let mut projects = vec![
        project(
            "p",
            None,
            vec![session("lead", "p", None), session("local", "p", Some("lead"))],
        ),
        project(
            "m-p",
            Some("cm_1"),
            vec![
                session("t_cloud", "m-p", None),
                session("t_grand", "m-p", Some("t_cloud")),
            ],
        ),
    ];
    let machines = [machine("cm_1", "cs_1", crate::cloud::CloudState::Ready)];
    adopt(&mut projects, &[child("cs_1", "lead")], &machines);
    assert_eq!(projects.len(), 1, "the emptied machine project goes");
    let some = |text: &str| Some(text.to_string());
    assert_eq!(
        rows(&projects),
        [
            ("lead".into(), "p".into(), None, None),
            ("local".into(), "p".into(), some("lead"), None),
            ("t_cloud".into(), "p".into(), some("lead"), some("cm_1")),
            ("t_grand".into(), "p".into(), some("t_cloud"), some("cm_1")),
        ]
    );
}

#[test]
fn an_unread_cloud_child_stands_in_under_its_parent_with_its_start_title() {
    let mut projects = vec![project("p", None, vec![session("lead", "p", None)])];
    let machines = [machine("cm_1", "cs_1", crate::cloud::CloudState::Sleeping)];
    adopt(
        &mut projects,
        &[child("cs_1", "lead"), child("cs_2", "lead")],
        &machines,
    );
    let sessions = &projects[0].sessions;
    assert_eq!(
        rows(&projects)[1..],
        [
            ("cs_1".into(), "p".into(), Some("lead".into()), Some("cm_1".into())),
            ("cs_2".into(), "p".into(), Some("lead".into()), None),
        ]
    );
    assert_eq!(sessions[1].title, "cs_1 work");
    assert_eq!(sessions[1].agent, SessionAgent::Codex);
}

#[test]
fn a_child_whose_parent_is_not_listed_stays_where_it_is() {
    let mut projects = vec![project("m-p", Some("cm_1"), vec![session("t_cloud", "m-p", None)])];
    let machines = [machine("cm_1", "cs_1", crate::cloud::CloudState::Ready)];
    adopt(&mut projects, &[child("cs_1", "gone")], &machines);
    assert_eq!(
        rows(&projects),
        [("t_cloud".into(), "m-p".into(), None, Some("cm_1".into()))]
    );
}
