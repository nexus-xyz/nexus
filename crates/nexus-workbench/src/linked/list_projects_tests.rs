use super::*;

fn project(id: &str, name: &str, path: &str, remotes: &[&str]) -> Project {
    Project {
        id: id.into(),
        name: name.into(),
        path: path.into(),
        branch: Some("main".into()),
        remotes: remotes.iter().map(ToString::to_string).collect(),
        added_at: 0,
        orchestration: false,
        pinned: false,
        archived: false,
        host: Default::default(),
    }
}

/// `path` from `/` as a full path on this system: Windows needs a drive.
fn abs(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{path}")
    } else {
        path.into()
    }
}

#[test]
fn selectors_resolve_collisions_and_keep_the_original_name() {
    let (one, two) = (abs("/one"), abs("/two"));
    let mut all = [
        project("1", "Shared", &one, &["https://github.com/acme/shared"]),
        project("2", "shared", &two, &[]),
        project("3", "Café-Ü", &abs("/three"), &[]),
    ];
    assert_eq!(start_with(&all, &all[0], Some("acme/shared")), "acme/shared");
    assert_eq!(start_with(&all, &all[1], None), two);
    assert_eq!(start_with(&all, &all[2], None), "Café-Ü");

    all[1].remotes = all[0].remotes.clone();
    assert_eq!(start_with(&all, &all[0], Some("acme/shared")), one);
    assert_eq!(start_with(&all, &all[1], Some("acme/shared")), two);
}

#[test]
fn the_id_names_a_project_whose_name_repo_and_folder_are_shared() {
    let remote = "https://github.com/acme/shared";
    let shared = abs("/shared");
    let all = [
        project("1", "Shared", &shared, &[remote]),
        project("2", "Shared", &shared, &[remote]),
    ];
    let selector = start_with(&all, &all[0], Some("acme/shared"));
    assert_eq!(selector, "1");
    assert_eq!(
        crate::project_lookup::open_project(&all, selector)
            .expect("open project")
            .id,
        all[0].id
    );
    assert_eq!(start_with(&all, &all[1], Some("acme/shared")), shared);
}

#[test]
fn matching_projects_filter_and_sort_by_caller_pin_name_and_folder() {
    let mut all = [
        project("one", "zebra", "/workspace/one", &[]),
        project("two", "zebRA", "/workspace/Two", &[]),
        project("three", "Alpha", "/three", &["git@github.com:Acme/Tools.git"]),
        project("four", "caller", "/workspace/four", &[]),
        project("five", "beta", "/five", &[]),
        project("archive", "Archived", "/workspace/old", &[]),
    ];
    all[0].pinned = true;
    all[1].pinned = true;
    all[5].archived = true;

    let ids = |query| {
        matching_projects(&all, "four", true, query)
            .into_iter()
            .map(|project| project.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(None), ["four", "one", "two", "three", "five"]);
    assert_eq!(ids(Some("zebra")), ["one", "two"]);
    assert_eq!(ids(Some("acme/tools")), ["three"]);
    assert_eq!(ids(Some("workspace")), ["four", "one", "two"]);
}
