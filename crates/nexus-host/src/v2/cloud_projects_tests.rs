//! A folder as the person's own copy of an organization's project on version 2: who offers it, what Gateway decides, and
//! where the project shows it. The shared scenario `cloud-projects` has the same steps against the fake servers.

use nexus_protocol::conformance::{AsyncTarget, Received};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::test_http::gateway_replies;

/// A Gateway where the person is in `prj_1`, and in `prj_old`, which is archived.
async fn gateway() -> String {
    let (url, _requests) = gateway_replies(50, |route, _| match route {
        "GET /v1/tenants/me" => (200, json!({"user": {"id": "user_1", "email": "a@example.com"}})),
        "GET /v1/projects/prj_1" => (
            200,
            json!({"id": "prj_1", "name": "Shop", "archivedAt": null, "repos": []}),
        ),
        "GET /v1/projects/prj_old" => (200, json!({"id": "prj_old", "archivedAt": "2026-12-01T00:00:00Z"})),
        "GET /v1/projects/prj_1/secrets" => (200, json!({"data": [{"name": "DATABASE_URL", "updatedBy": "user_2"}]})),
        _ => (
            404,
            json!({"error": {"code": "project_not_found", "message": "No such project."}}),
        ),
    })
    .await;
    url
}

fn signs_in(host: &Host, url: &str, org: &str) {
    let own = host.server.local.as_ref().expect("the service");
    own.sign_in(url, "t", &format!("{url}|{org}"));
}

/// The service that a Nexus app started, signed in to `org_1`, and an app that said hello. `lists`: the service keeps
/// the lists that such an app reads.
async fn service(url: &str, lists: bool) -> (Host, Vec<Value>) {
    let mut host = made(&[], json!({})).await;
    host.signs_out();
    signs_in(&host, url, "org_1");
    if lists {
        host.keeps_servers();
    }
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(&mut host).await;
    let features = hello["hello"]["features"].as_array().expect("features").clone();
    (host, features)
}

/// A call whose answer waits for the stand-in Gateway, which works outside the test's clock.
async fn asks(host: &mut Host, name: &str, args: Value) -> Value {
    host.send(json!({"id": 1, "call": name, "args": args})).await;
    for _ in 0..200 {
        if let Received::Frame(frame) = host.receive().await {
            return frame;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        host.settle().await;
    }
    panic!("{name} got no answer");
}

async fn adds(host: &mut Host) -> String {
    let folder = host.folder().join("copy");
    std::fs::create_dir_all(&folder).expect("a folder");
    let args = json!({"folder": folder, "picked": true, "idempotencyKey": "k-add"});
    let added = call(host, "addProject", args).await;
    added["ok"]["project"]["id"].as_str().expect("a project").to_owned()
}

fn update(project: &str, change: Value, key: &str) -> Value {
    let mut args = json!({"project": project, "idempotencyKey": key});
    let fields = change.as_object().expect("fields").clone();
    args.as_object_mut().expect("arguments").extend(fields);
    args
}

#[test]
fn a_link_that_gateway_allows_shows_wherever_the_project_does() {
    on_a_still_clock(async {
        let url = gateway().await;
        let (mut host, features) = service(&url, true).await;
        assert!(features.contains(&json!("cloudProjects")));
        let project = adds(&mut host).await;

        let linked = asks(
            &mut host,
            "updateProject",
            update(&project, json!({"cloud": "prj_1"}), "k-1"),
        )
        .await;
        assert_eq!(linked["ok"]["project"]["cloud"], "prj_1", "{linked}");
        let read = asks(&mut host, "getProjectSettings", json!({"project": project})).await;
        assert_eq!(read["ok"]["project"]["cloud"], "prj_1");
        assert_eq!(read["ok"]["missingSecrets"], json!(["DATABASE_URL"]), "names alone");
        let listed = call(&mut host, "listProjects", json!({})).await;
        let listed = listed["ok"]["projects"].as_array().expect("projects").clone();
        let ours = listed.iter().find(|row| row["id"] == *project).expect("the project");
        assert_eq!(ours["cloud"], "prj_1");

        // The link is of one organization. Another one of the same person has its own.
        signs_in(&host, &url, "org_2");
        let other = call(&mut host, "getProjectSettings", json!({"project": project})).await;
        assert_eq!(other["ok"]["project"].get("cloud"), None);
        signs_in(&host, &url, "org_1");

        let args = update(&project, json!({"cloud": ""}), "k-2");
        let gone = asks(&mut host, "updateProject", args).await;
        assert!(gone["ok"].is_object(), "{gone}");
        assert_eq!(gone["ok"]["project"].get("cloud"), None);
        assert_eq!(gone["ok"].get("missingSecrets"), None);
    });
}

#[test]
fn a_project_that_gateway_does_not_give_changes_nothing() {
    on_a_still_clock(async {
        let url = gateway().await;
        let (mut host, _) = service(&url, true).await;
        let project = adds(&mut host).await;
        for (cloud, key) in [("prj_other", "k-1"), ("prj_old", "k-2")] {
            let args = update(&project, json!({"name": "New", "cloud": cloud}), key);
            let refused = asks(&mut host, "updateProject", args).await;
            assert_eq!(refused["error"]["code"], "invalid_request", "{refused}");
            assert_eq!(refused["error"]["param"], "cloud");
        }
        let read = call(&mut host, "getProjectSettings", json!({"project": project})).await;
        assert_eq!(read["ok"]["project"]["name"], "copy");
        assert_eq!(read["ok"]["project"].get("cloud"), None);
    });
}

/// The Nexus app that keeps the links itself runs the same service. It must not offer a second way to change them.
#[test]
fn a_service_of_an_app_that_keeps_the_links_offers_none() {
    on_a_still_clock(async {
        let url = gateway().await;
        let (mut host, features) = service(&url, false).await;
        assert!(!features.contains(&json!("cloudProjects")));
        let project = adds(&mut host).await;
        let args = update(&project, json!({"cloud": "prj_1"}), "k-1");
        let refused = asks(&mut host, "updateProject", args).await;
        assert_eq!(refused["error"]["param"], "cloud", "{refused}");
    });
}

/// The project has no repository, so nothing here needs a network. The clone of each one has its own tests
/// (`nexus_workbench::workspace`).
#[test]
fn a_cloned_project_is_linked_and_never_takes_a_folder_that_holds_something_else() {
    on_a_still_clock(async {
        let url = gateway().await;
        let (mut host, features) = service(&url, true).await;
        assert!(features.contains(&json!("cloudClones")));
        let into = host.folder().join("copies");
        std::fs::create_dir_all(into.join("Shop")).expect("a folder");
        std::fs::write(into.join("Shop/notes.txt"), "mine").expect("a file");
        let clone = |cloud: &str, key: &str| json!({"cloud": cloud, "into": into, "idempotencyKey": key});
        let refused = asks(&mut host, "cloneCloudProject", clone("prj_other", "k-1")).await;
        assert_eq!(refused["error"]["param"], "cloud", "{refused}");

        let mut projects = Vec::new();
        for key in ["k-2", "k-3"] {
            let started = asks(&mut host, "cloneCloudProject", clone("prj_1", key)).await;
            assert_eq!(started["ok"]["clone"]["source"], "Shop", "{started}");
            let id = started["ok"]["clone"]["id"].as_str().expect("an id").to_owned();
            projects.push(ends(&mut host, &id).await);
        }
        assert_eq!(projects[0], projects[1], "the project's own copy is used again");
        let read = call(&mut host, "getProjectSettings", json!({"project": projects[0]})).await;
        assert_eq!(read["ok"]["project"]["cloud"], "prj_1", "{read}");
        assert_eq!(read["ok"]["project"]["name"], "Shop-2");
        assert_eq!(
            std::fs::read_to_string(into.join("Shop/notes.txt")).expect("the file"),
            "mine"
        );
        assert!(!into.join("Shop-3").exists());
    });
}

/// The project that clone `id` became.
async fn ends(host: &mut Host, id: &str) -> Value {
    for _ in 0..500 {
        let clones = host.server.api.project_clones();
        let clone = clones.iter().find(|clone| clone.id == id).expect("the clone");
        assert!(clone.error.is_none(), "{clone:?}");
        if let Some(project) = &clone.project {
            return json!(project);
        }
        // The setup's shell works outside the test's clock.
        std::thread::sleep(std::time::Duration::from_millis(20));
        host.settle().await;
    }
    panic!("the clone never ended");
}
