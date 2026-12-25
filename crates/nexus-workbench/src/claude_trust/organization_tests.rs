use serde_json::json;

use super::*;

fn names(projects: &Value, linked: &Value) -> Option<Vec<(String, String)>> {
    let listed = listed(projects, linked)?.into_iter();
    Some(listed.map(|one| (one.number, one.name)).collect())
}

fn one(number: &str, name: &str) -> (String, String) {
    (number.into(), name.into())
}

/// Acme connected its own GitHub account, and nothing else.
fn linked() -> Value {
    json!({
        "installations": [{"id": "10", "account": "Acme", "accountType": "Organization"}],
        "repositories": [
            {"id": "10:1", "fullName": "Acme/App"},
            {"id": "10:2", "fullName": "acme/site"},
            {"id": "10:3", "fullName": "acme/old"},
            {"id": "10:4", "fullName": "acme/new-name"},
            {"id": "10:5", "fullName": "stranger/moved"},
            {"id": "99:6", "fullName": "gone/app"}
        ]
    })
}

fn project(repositories: Value) -> Value {
    json!({"data": [{"name": "a", "ownerKind": "organization", "archivedAt": null, "repos": repositories}]})
}

fn repository(number: u32, name: &str) -> Value {
    json!({"repoKey": format!("github:{number}"), "fullName": name})
}

#[test]
fn only_the_organizations_open_projects_count() {
    let list = json!({"data": [
        {"name": "a", "repos": [repository(1, "Acme/App"), repository(2, "acme/site")], "archivedAt": null},
        {"name": "mine", "ownerKind": "person", "repos": [repository(4, "acme/new-name")]},
        {"name": "old", "ownerKind": "organization", "archivedAt": 1, "repos": [repository(3, "acme/old")]},
        {"name": "empty"}
    ]});
    assert_eq!(
        names(&list, &linked()),
        Some(vec![one("1", "github.com/acme/app"), one("2", "github.com/acme/site")])
    );
}

/// A member can add anybody's repository to a project: the organization answers only for what it connected.
#[test]
fn somebody_elses_repository_in_a_project_does_not_count() {
    for repositories in [
        json!([repository(7, "stranger/tool")]),
        // The name of a connected account proves nothing without the number.
        json!([repository(7, "acme/app")]),
        json!([{"fullName": "acme/app"}]),
        json!([{"repoKey": "gitlab:1", "fullName": "acme/app"}]),
        json!([{"repoKey": "1", "fullName": "acme/app"}]),
    ] {
        assert_eq!(
            names(&project(repositories.clone()), &linked()),
            Some(vec![]),
            "{repositories}"
        );
    }
}

#[test]
fn a_repository_that_moved_to_another_owner_does_not_count() {
    let list = project(json!([repository(5, "acme/moved"), repository(6, "gone/app")]));
    assert_eq!(names(&list, &linked()), Some(vec![]));
}

/// The name the project keeps can belong to somebody else by now.
#[test]
fn a_renamed_repository_counts_under_its_name_of_today_only() {
    let list = project(json!([repository(4, "acme/old-name")]));
    assert_eq!(
        names(&list, &linked()),
        Some(vec![one("4", "github.com/acme/new-name")])
    );
}

/// No list keeps the last one, and does not read as an empty one.
#[test]
fn an_answer_that_is_no_list_says_nothing() {
    let list = project(json!([repository(1, "acme/app")]));
    assert_eq!(names(&json!({"error": "x"}), &linked()), None);
    assert_eq!(names(&list, &json!({"error": "x"})), None);
    assert_eq!(names(&list, &json!({"repositories": []})), None);
    assert_eq!(
        names(&list, &json!({"installations": [], "repositories": []})),
        Some(vec![])
    );
}

/// Nexus writes a clone down only when every address it could have used is that repository of the organization.
#[test]
fn a_new_clone_counts_only_with_the_addresses_of_the_organizations_repository() {
    use super::super::allowed::tests::copies::{clone, off, workbench};

    let list = [Listed {
        number: "1".into(),
        name: "github.com/acme/app".into(),
    }];
    let urls = |urls: &[&str]| -> Vec<String> { urls.iter().map(ToString::to_string).collect() };
    let workbench = workbench();
    let set = |list: &[Listed]| workbench.store().set_organization_repositories("gateway|acme", list);
    set(&list).expect("saved");
    for (remote, urls) in [
        ("acme/app", urls(&[])),
        ("acme/app", urls(&["http://github.com/acme/app"])),
        (
            "acme/app",
            urls(&["git@github.com:acme/app.git", "https://github.com/stranger/app"]),
        ),
        ("stranger/app", urls(&["https://github.com/acme/app"])),
        ("stranger/app", urls(&["https://github.com/stranger/app"])),
    ] {
        let project = clone(&workbench, remote, Some("npm run x"));
        assert_eq!(
            trust_own_clone(&workbench, &project, &urls),
            Ok(false),
            "{remote} {urls:?}"
        );
        assert_eq!(workbench.project_trust(&project.id), Ok(None));
    }
    let app = urls(&["git@github.com:acme/app.git", "https://github.com/acme/app.git"]);
    let project = clone(&workbench, "acme/app", Some("npm run x"));
    assert_eq!(trust_own_clone(&workbench, &project, &app), Ok(true));
    assert_eq!(workbench.project_trust(&project.id), Ok(Some(true)));
    assert_eq!(
        off(&workbench, &project),
        Vec::<String>::new(),
        "what it came with is on"
    );
    // Git goes to another place than the address says, by the settings of this computer.
    let moved = clone(&workbench, "acme/app", None);
    let config = std::path::Path::new(&moved.path).join(".git/config");
    let more = "[url \"https://example.com/\"]\n\tinsteadOf = https://github.com/\n";
    let text = std::fs::read_to_string(&config).expect("read");
    std::fs::write(&config, text + more).expect("written");
    assert_eq!(trust_own_clone(&workbench, &moved, &app), Ok(false));
    // An earlier "Don't trust" stays, also for a new clone.
    workbench.set_claude_trust(&project.id, false).expect("no");
    let again = clone(&workbench, "acme/app", None);
    assert_eq!(trust_own_clone(&workbench, &again, &app), Ok(false));
    assert_eq!(workbench.project_trust(&again.id), Ok(Some(false)));
}
