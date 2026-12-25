use serde_json::json;

use super::*;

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
        Some(vec![
            "github.com/acme/app".to_string(),
            "github.com/acme/site".to_string()
        ])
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
        Some(vec!["github.com/acme/new-name".to_string()])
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
