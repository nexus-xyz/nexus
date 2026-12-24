//! `cloneProject` with a real repository, and what a watch on the projects says of it. The shared scenarios have the
//! rest.

use nexus_protocol::conformance::{AsyncTarget, Received};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::played_folder::{git, write};
use super::watch_tests::{call, host};

/// The pushes until `last` takes one.
async fn pushes(host: &mut Host, last: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut seen = Vec::new();
    for _ in 0..200 {
        while let Received::Frame(frame) = host.receive().await {
            assert_eq!(frame["event"], "projectsChanged", "{frame}");
            seen.push(frame["payload"].clone());
            if last(&frame["payload"]) {
                return seen;
            }
        }
        // git works outside the test's clock.
        std::thread::sleep(std::time::Duration::from_millis(20));
        host.settle().await;
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
    }
    panic!("the last push never came: {seen:?}");
}

fn ended(push: &Value) -> bool {
    let clones = push["clones"].as_array().into_iter().flatten();
    clones.into_iter().any(|clone| clone["state"] != "running")
}

#[test]
fn a_clone_becomes_a_project_that_nobody_trusted_yet() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let source = host.folder().join("source");
        std::fs::create_dir(&source).expect("a folder");
        git(&source, &["init", "--quiet", "--initial-branch=main"]);
        write(&source, "README.md", "Hello");
        git(&source, &["add", "."]);
        let commit = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "one",
        ];
        git(&source, &commit);
        let into = host.folder().join("clones");
        // On Windows it is `file:///C:/…`.
        let path = source.to_str().expect("a path").replace('\\', "/");
        let address = format!("file:///{}", path.trim_start_matches('/'));
        let watch = call(&mut host, "watchProjects", json!({})).await;
        assert!(watch["ok"]["sub"].is_number(), "{watch}");
        let first = pushes(&mut host, |push| push["reset"] == true).await;
        assert_eq!(first[0]["projects"], json!([]));

        let clone = |key: &str| json!({"source": address, "into": into, "idempotencyKey": key});
        let started = call(&mut host, "cloneProject", clone("k-1")).await["ok"]["clone"].take();
        assert_eq!(started["state"], "running", "{started}");
        let said = pushes(&mut host, ended).await;
        let done = &said.last().expect("a push")["clones"][0];
        assert_eq!(
            (&done["id"], &done["state"]),
            (&started["id"], &json!("done")),
            "{done}"
        );
        let listed = call(&mut host, "listProjects", json!({})).await["ok"]["projects"].take();
        assert_eq!(listed[0]["id"], done["project"]);
        assert_eq!(
            (&listed[0]["name"], &listed[0]["git"]),
            (&json!("source"), &json!(true))
        );
        assert!(into.join("source/README.md").is_file());
        let project = done["project"].as_str().expect("the project");
        let trust = host.server.api.workbench().claude_trust(project).expect("its trust");
        assert_eq!(trust.trusted, None);

        // The same key again is the same clone. A new one finds the folder taken.
        let again = call(&mut host, "cloneProject", clone("k-1")).await["ok"]["clone"].take();
        assert_eq!(again["id"], started["id"]);
        call(&mut host, "cloneProject", clone("k-2")).await;
        let said = pushes(&mut host, ended).await;
        let failed = &said.last().expect("a push")["clones"][0];
        assert_eq!(failed["error"]["code"], "clone_failed", "{failed}");
        let listed = call(&mut host, "listProjects", json!({})).await["ok"]["projects"].take();
        assert_eq!(listed.as_array().map(Vec::len), Some(1));
    });
}
