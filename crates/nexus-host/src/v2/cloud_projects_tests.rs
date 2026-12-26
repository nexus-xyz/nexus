//! A folder as the person's own copy of an organization's project on version 2: who offers it, what Gateway decides, and
//! where the project shows it. The shared scenario `cloud-projects` has the same steps against the fake servers.

use nexus_protocol::conformance::{AsyncTarget, Received};
#[cfg(unix)]
use nexus_protocol::projects::RepositoryCloneState;
use nexus_protocol::projects::{CloneState, ProjectClone};
use serde_json::{Value, json};

#[cfg(unix)]
use super::bare_machine::BareMachine;
use super::conformance_tests::{Host, on_a_still_clock};
#[cfg(unix)]
use super::played_folder::git;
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
        "GET /v1/projects/prj_two" => {
            let repos = json!([{"fullName": "acme/web"}, {"fullName": "acme/api"}]);
            (
                200,
                json!({"id": "prj_two", "name": "Two", "archivedAt": null, "repos": repos}),
            )
        }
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
            let clone = ends(&mut host, &id).await;
            assert!(clone.error.is_none(), "{clone:?}");
            projects.push(clone.project.expect("a project"));
        }
        assert_eq!(projects[0], projects[1], "the project's own copy is used again");
        let read = asks(&mut host, "getProjectSettings", json!({"project": projects[0]})).await;
        assert_eq!(read["ok"]["project"]["cloud"], "prj_1", "{read}");
        assert_eq!(read["ok"]["project"]["name"], "Shop-2");
        assert_eq!(
            std::fs::read_to_string(into.join("Shop/notes.txt")).expect("the file"),
            "mine"
        );
        assert!(!into.join("Shop-3").exists());
    });
}

/// Clone `id` once it ended.
async fn ends(host: &mut Host, id: &str) -> ProjectClone {
    for _ in 0..500 {
        let clones = host.server.api.project_clones();
        let clone = clones.iter().find(|clone| clone.id == id).expect("the clone");
        if clone.state != CloneState::Running {
            return clone.clone();
        }
        // git and the setup's shell work outside the test's clock.
        std::thread::sleep(std::time::Duration::from_millis(20));
        host.settle().await;
    }
    panic!("the clone never ended");
}

/// Makes GitHub a folder of this computer, `github`, for the engine's own git. Its `gh` knows every repository.
#[cfg(unix)]
fn github_is_here(host: &Host) -> std::path::PathBuf {
    use nexus_workbench::process::write_fake_script;

    let home = host.folder().parent().expect("the home folder");
    let (github, programs) = (home.join("github"), home.join("programs"));
    let paths = std::env::var_os("PATH").expect("a PATH");
    let mut gits = std::env::split_paths(&paths).map(|folder| folder.join("git"));
    let git = gits.find(|git| git.is_file()).expect("git");
    let git = format!(
        "#!/bin/sh\nexec '{}' -c 'url.file://{}/.insteadOf=https://github.com/' \"$@\"\n",
        git.display(),
        github.display()
    );
    write_fake_script(&programs.join("git"), &git);
    std::fs::remove_file(home.join(BareMachine::GH)).expect("the gh that refuses");
    let gh = r#"#!/bin/sh
case "$1 $2" in
"repo view") printf '{"name":"%s","url":"https://github.com/%s"}' "${3#*/}" "$3" ;;
*) exit 1 ;;
esac
"#;
    write_fake_script(&home.join(BareMachine::GH), gh);
    github
}

/// A repository `acme/<name>` on the GitHub of [`github_is_here`].
#[cfg(unix)]
fn on_github(github: &std::path::Path, name: &str) {
    let repository = github.join(format!("acme/{name}.git"));
    std::fs::create_dir_all(&repository).expect("a folder");
    git(&repository, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(repository.join("README.md"), name).expect("a file");
    git(&repository, &["add", "."]);
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    git(&repository, &[&who[..], &["commit", "-qm", "one"]].concat());
}

/// Rust finds no script for `git` on Windows.
#[cfg(unix)]
#[test]
fn a_second_clone_takes_only_the_repository_that_failed() {
    on_a_still_clock(async {
        let url = gateway().await;
        let (mut host, _) = service(&url, true).await;
        let github = github_is_here(&host);
        on_github(&github, "web");
        let into = host.folder().join("copies");
        let clone = |key: &str| json!({"cloud": "prj_two", "into": into, "idempotencyKey": key});
        let states = |clone: &ProjectClone| -> Vec<(String, RepositoryCloneState)> {
            let repositories = clone.repositories.iter();
            repositories
                .map(|one| (one.source.clone(), one.state.clone()))
                .collect()
        };
        let (web, api) = ("acme/web".to_owned(), "acme/api".to_owned());

        let started = asks(&mut host, "cloneCloudProject", clone("k-1")).await;
        let id = started["ok"]["clone"]["id"].as_str().expect("an id").to_owned();
        let half = ends(&mut host, &id).await;
        assert_eq!(half.state, CloneState::Failed);
        let (done, failed) = (RepositoryCloneState::Done, RepositoryCloneState::Failed);
        assert_eq!(
            states(&half),
            [(web.clone(), done.clone()), (api.clone(), failed)],
            "{half:?}"
        );
        assert!(half.repositories[1].error.is_some());
        let listed = call(&mut host, "listProjects", json!({})).await;
        assert_eq!(listed["ok"]["projects"], json!([]), "half a project is no project");

        // The person works in the one that is there. A second clone of it would lose this.
        std::fs::write(into.join("Two/web/work.txt"), "mine").expect("a file");
        std::fs::remove_dir_all(github.join("acme/web.git")).expect("the first repository goes away");
        on_github(&github, "api");
        let started = asks(&mut host, "cloneCloudProject", clone("k-2")).await;
        let id = started["ok"]["clone"]["id"].as_str().expect("an id").to_owned();
        let whole = ends(&mut host, &id).await;
        assert_eq!(states(&whole), [(web, done.clone()), (api, done)], "{whole:?}");
        assert_eq!((&whole.state, &whole.error), (&CloneState::Done, &None));
        let read = |file: &str| std::fs::read_to_string(into.join("Two").join(file)).expect("the file");
        assert_eq!(
            (read("web/work.txt"), read("api/README.md")),
            ("mine".into(), "api".into())
        );
        let mut names: Vec<_> = std::fs::read_dir(into.join("Two"))
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["api", "web"], "no hidden folder stays");
        let project = whole.project.expect("a project");
        let listed = call(&mut host, "listProjects", json!({})).await;
        assert_eq!(listed["ok"]["projects"][0]["id"], *project);
        assert_eq!(listed["ok"]["projects"][0]["cloud"], "prj_two");
    });
}
