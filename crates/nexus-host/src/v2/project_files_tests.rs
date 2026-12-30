//! `searchProjectFiles` on a project that this host added: the shared scenario's fake folders are no folders here.

use std::path::PathBuf;

use nexus_protocol::conformance::{AsyncTarget, SetupWorkspace};
use serde_json::json;

use super::conformance_tests::on_a_still_clock;
use super::played_folder::{git, make, write};
use super::watch_tests::{call, host};

#[test]
fn a_project_names_its_files_before_any_session() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let folder = PathBuf::from(host.vars()["folder"].as_str().expect("the folder"));
        let clone = folder.join("backend");
        let files = json!({"src/main.rs": {"text": "main\n"}});
        let files = serde_json::from_value(files).expect("files");
        make(
            &clone,
            &SetupWorkspace {
                files,
                ..SetupWorkspace::default()
            },
        );
        git(&clone, &["remote", "add", "origin", "https://github.com/acme/api.git"]);
        write(&clone, "src/draft.rs", "draft\n");
        let args = json!({"folder": folder, "picked": true, "idempotencyKey": "project"});
        let added = call(&mut host, "addProject", args).await;
        let project = added["ok"]["project"]["id"].clone();
        assert!(project.is_string(), "{added}");

        let args = json!({"project": project, "query": "src", "by": "name", "repositories": ["acme/api"]});
        let found = call(&mut host, "searchProjectFiles", args).await;
        assert_eq!(
            found["ok"]["matches"],
            json!([
                {"path": "backend/src/draft.rs", "cloudPath": "api/src/draft.rs"},
                {"path": "backend/src/main.rs", "cloudPath": "api/src/main.rs", "tracked": true},
            ]),
            "{found}"
        );
        let unknown = call(
            &mut host,
            "searchProjectFiles",
            json!({"project": "pr_none", "query": "", "by": "name"}),
        )
        .await;
        assert_eq!(unknown["error"]["param"], "project", "{unknown}");
    });
}
