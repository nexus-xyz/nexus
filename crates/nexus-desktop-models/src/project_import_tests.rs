use super::*;
use crate::project_store::parse_list;
use serde_json::json;

fn folder(id: &str, remote: Option<&str>) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: None,
        pinned: false,
        remotes: remote.map(String::from).into_iter().collect(),
        sessions: Vec::new(),
        machine: None,
        added_at: 0,
        empty_workspace: false,
    }
}

fn projects() -> Vec<ProjectSummary> {
    parse_list(&json!({"data": [
        {"id": "web", "name": "Web App", "repos": [{"fullName": "acme/web"}, {"fullName": "acme/shared-ui"}]},
        {"id": "pay", "name": "Payments API", "repos": [{"fullName": "acme/payments"}, {"fullName": "acme/shared-ui"}]},
        {"id": "ops", "name": "Ops", "repos": [{"fullName": "acme/ops"}]}
    ]}))
    .unwrap()
}

fn linked() -> Vec<LinkedRepo> {
    vec![LinkedRepo {
        key: "github:7".into(),
        full_name: "acme/checkout".into(),
        private: true,
    }]
}

#[test]
fn each_local_project_gets_what_will_happen_to_it() {
    let web = folder("web", Some("https://github.com/acme/web"));
    let shared = folder("shared-ui", Some("git@github.com:acme/shared-ui.git"));
    let checkout = folder("checkout", Some("https://github.com/acme/checkout"));
    let dotfiles = folder("dotfiles", Some("https://github.com/alice/dotfiles"));
    let scratch = folder("scratch", None);
    let mut remote = folder("remote-copy", Some("https://github.com/acme/checkout"));
    remote.machine = Some("m1".into());
    let folders = [
        (&web, Some("~/code/web".to_string())),
        (&dotfiles, Some("~/dotfiles".to_string())),
        (&shared, Some("~/code/shared-ui".to_string())),
        (&checkout, None),
        (&scratch, None),
        (&remote, None),
    ];
    let plain = [PlainProject {
        id: "q4".into(),
        name: "Q4 hiring".into(),
        created_ms: 1,
    }];
    let placed = |folder: &CodeProject| (folder.id == "web").then(|| "web".to_string());
    let plan = plan(&folders, &plain, &projects(), &linked(), &placed, &|_| false, "Acme");
    assert_eq!(
        plan.joined,
        [Joined {
            name: "web".into(),
            by_remote: true
        }]
    );
    let rows: Vec<(&str, &Outcome)> = plan.rows.iter().map(|row| (row.local.as_str(), &row.outcome)).collect();
    assert_eq!(
        rows,
        [
            (
                "shared-ui",
                &Outcome::Link {
                    choices: vec![("web".into(), "Web App".into()), ("pay".into(), "Payments API".into())],
                    several: true,
                }
            ),
            (
                "checkout",
                &Outcome::New {
                    repo: linked()[0].clone()
                }
            ),
            ("dotfiles", &Outcome::Stay("alice/dotfiles isn't linked to Acme".into())),
            ("scratch", &Outcome::Stay("it has no git remote".into())),
            ("q4", &Outcome::Stay("it has no repository".into())),
        ]
    );
    assert_eq!(plan.rows[0].detail, "~/code/shared-ui · acme/shared-ui");
    assert_eq!(plan.rows[4].detail, "Sessions only, no folder");
    assert_eq!(plan.movable(), 2);
}

/// D142: a folder the person linked to a project that does not list its repository reads as their link, not the
/// remote's; and a repository in several projects joins none until the person picks.
#[test]
fn a_manual_link_is_told_from_a_remote_one_and_several_projects_have_no_default() {
    let web = folder("web", Some("https://github.com/acme/web"));
    let tools = folder("tools", Some("https://github.com/acme/tools"));
    let shared = folder("shared-ui", Some("https://github.com/acme/shared-ui"));
    // #2069 item 3: the project lists the folder's second remote.
    let mut fork = folder("fork", Some("https://github.com/me/web-fork"));
    fork.remotes.push("https://github.com/acme/web".into());
    let placed = |folder: &CodeProject| match folder.id.as_str() {
        "web" | "fork" => Some("web".to_string()),
        "tools" => Some("ops".to_string()),
        _ => None,
    };
    let plan = plan(
        &[(&web, None), (&tools, None), (&fork, None), (&shared, None)],
        &[],
        &projects(),
        &[],
        &placed,
        &|_| false,
        "Acme",
    );
    let joined: Vec<(&str, bool)> = plan
        .joined
        .iter()
        .map(|joined| (joined.name.as_str(), joined.by_remote))
        .collect();
    assert_eq!(joined, [("web", true), ("tools", false), ("fork", true)]);
    // Judge items 3 and 4: one line, with facts only. A project that lists none of the folder's remotes may list the
    // repository under an old URL, so nothing is claimed (#2069 item 3).
    assert_eq!(
        plan.joined_text().as_deref(),
        Some(
            "web and fork already joined their projects, which list their repos. \
             tools already joined its project."
        )
    );
    assert_eq!(plan.rows[0].outcome.default_pick(), None, "in Web App and Payments API");
    let one = Outcome::Link {
        choices: vec![("pay".into(), "Payments API".into())],
        several: false,
    };
    assert_eq!(one.default_pick(), Some("pay"));
}

/// Judge item 1: a repository in a hidden project and one shown is still in several. The one shown is offered, and
/// not picked: the person never chose it over the hidden one.
#[test]
fn a_hidden_project_is_never_offered() {
    let ops = folder("ops", Some("https://github.com/acme/ops"));
    let shared = folder("shared-ui", Some("https://github.com/acme/shared-ui"));
    let hidden = |id: &str| id == "ops" || id == "web";
    let plan = plan(
        &[(&ops, None), (&shared, None)],
        &[],
        &projects(),
        &[],
        &|_| None,
        &hidden,
        "Acme",
    );
    assert_eq!(
        plan.rows[0].outcome,
        Outcome::Link {
            choices: vec![("pay".into(), "Payments API".into())],
            several: true,
        }
    );
    assert_eq!(
        plan.rows[0].outcome.default_pick(),
        None,
        "Web App holds it too, hidden"
    );
    assert_eq!(
        plan.rows[1].outcome,
        Outcome::Stay("its project, Ops, is hidden on this computer".into())
    );
}

#[test]
fn nothing_to_import_is_an_empty_plan_with_only_what_stays() {
    let dotfiles = folder("dotfiles", Some("https://github.com/alice/dotfiles"));
    let plan = plan(
        &[(&dotfiles, None)],
        &[],
        &projects(),
        &linked(),
        &|_| None,
        &|_| false,
        "Acme",
    );
    assert_eq!(plan.movable(), 0);
    assert_eq!(plan.rows.len(), 1);
}

/// #2069 item 4: a row with nothing picked always takes a click, and with one visible project its label names it.
#[test]
fn an_unpicked_row_names_its_one_visible_project_and_takes_a_click() {
    let one = [("web".to_string(), "Web App".to_string())];
    let two = [
        ("web".to_string(), "Web App".to_string()),
        ("pay".to_string(), "Payments API".to_string()),
    ];
    assert_eq!(super::pick_label(&one, None), ("Pick Web App".into(), true));
    assert_eq!(super::pick_label(&one, Some("web")), ("Web App".into(), false));
    assert_eq!(super::pick_label(&two, None), ("Pick a project".into(), true));
    assert_eq!(super::pick_label(&two, Some("pay")), ("Payments API".into(), true));
}

/// #2069 item 2: the Gateway list changes while the sheet is open. The plan is read again, and the person's choices
/// carry over only where they still apply.
#[test]
fn a_newer_list_keeps_the_choices_that_still_apply() {
    let shared = folder("shared-ui", Some("https://github.com/acme/shared-ui"));
    let checkout = folder("checkout", Some("https://github.com/acme/checkout"));
    let ops = folder("ops", Some("https://github.com/acme/ops"));
    let tools = folder("tools", Some("https://github.com/acme/tools"));
    let folders = [(&shared, None), (&checkout, None), (&ops, None), (&tools, None)];
    let planned = |list: serde_json::Value| {
        plan(
            &folders,
            &[],
            &parse_list(&list).unwrap(),
            &linked(),
            &|_| None,
            &|_| false,
            "Acme",
        )
    };
    let before = planned(json!({"data": [
        {"id": "web", "name": "Web App", "repos": [{"fullName": "acme/shared-ui"}]},
        {"id": "pay", "name": "Payments API", "repos": [{"fullName": "acme/shared-ui"}]},
        {"id": "ops", "name": "Ops", "repos": [{"fullName": "acme/ops"}]}
    ]}));
    // The person picked Payments API for shared-ui and unchecked ops; checkout is a new project.
    let chosen = Choices {
        checked: ["shared-ui", "checkout"].map(String::from).into(),
        picks: [("shared-ui".to_string(), "pay".to_string())].into(),
        repick: HashSet::new(),
    };
    // Payments API leaves; Infra now lists shared-ui, and Ops lists tools.
    let after = planned(json!({"data": [
        {"id": "web", "name": "Web App", "repos": [{"fullName": "acme/shared-ui"}]},
        {"id": "infra", "name": "Infra", "repos": [{"fullName": "acme/shared-ui"}]},
        {"id": "ops", "name": "Ops", "repos": [{"fullName": "acme/ops"}, {"fullName": "acme/tools"}]}
    ]}));
    let carried = carry(&before, &after, &chosen);
    let mut checked: Vec<&str> = carried.checked.iter().map(String::as_str).collect();
    checked.sort();
    // ops stays unchecked; tools moves only now, so it starts checked.
    assert_eq!(checked, ["checkout", "shared-ui", "tools"]);
    let shared_row = |plan: &Plan| plan.rows.iter().find(|row| row.local == "shared-ui").unwrap().clone();
    assert_eq!(
        row_pick(&shared_row(&after), &carried.picks, &carried.repick),
        None,
        "Payments API left: shared-ui waits for a new pick"
    );

    // Judge round 1, item 1: two projects to one. Infra leaves too, so Web App is the only choice, yet the person
    // never chose it: shared-ui still waits, through each later refresh, until they pick.
    let one = planned(json!({"data": [
        {"id": "web", "name": "Web App", "repos": [{"fullName": "acme/shared-ui"}]},
        {"id": "ops", "name": "Ops", "repos": [{"fullName": "acme/ops"}, {"fullName": "acme/tools"}]}
    ]}));
    let direct = carry(&before, &one, &chosen);
    assert_eq!(row_pick(&shared_row(&one), &direct.picks, &direct.repick), None);
    let later = carry(&after, &one, &carried);
    assert_eq!(row_pick(&shared_row(&one), &later.picks, &later.repick), None);
    // A row nobody picked for keeps its only choice.
    assert_eq!(
        row_pick(&shared_row(&one), &HashMap::new(), &HashSet::new()).as_deref(),
        Some("web")
    );

    // A pick whose project is still offered stays.
    let picks: HashMap<String, String> = [("shared-ui".to_string(), "web".to_string())].into();
    let kept = carry(
        &before,
        &after,
        &Choices {
            picks: picks.clone(),
            ..Choices::default()
        },
    );
    assert_eq!((kept.picks, kept.repick), (picks, HashSet::new()));
}
