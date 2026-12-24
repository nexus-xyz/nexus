use serde_json::json;

use super::*;

#[test]
fn only_the_organizations_open_projects_count() {
    let list = json!({"data": [
        {"name": "a", "repos": [{"fullName": "Acme/App"}, {"fullName": "acme/site"}], "archivedAt": null},
        {"name": "mine", "ownerKind": "person", "repos": [{"fullName": "me/own"}]},
        {"name": "old", "ownerKind": "organization", "archivedAt": 1, "repos": [{"fullName": "acme/old"}]},
        {"name": "empty"}
    ]});
    assert_eq!(
        names(&list),
        Some(vec![
            "github.com/acme/app".to_string(),
            "github.com/acme/site".to_string()
        ])
    );
    // No list: it keeps the last one, and does not read as an empty one.
    assert_eq!(names(&json!({"error": "x"})), None);
}
