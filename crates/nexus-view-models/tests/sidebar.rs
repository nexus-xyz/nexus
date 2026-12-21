//! Plays `fixtures/sidebar/*.json`: README.md in `fixtures/` describes a case.

use nexus_protocol::rows::{Project, SessionKind, SessionRow};
use nexus_session_types::attention::Mark;
use nexus_view_models::sidebar::{Arrangement, DEFAULT_SECTION, Group, Input, Row, Sidebar};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    projects: Vec<Value>,
    sessions: Vec<Map<String, Value>>,
    #[serde(default)]
    arrangement: Arrangement,
    open: Option<String>,
    #[serde(default)]
    query: String,
    #[serde(default)]
    now: i64,
    expect: Value,
}

fn play(text: &str) {
    let file: File = serde_json::from_str(text).expect("a fixture file");
    assert!(!file.cases.is_empty());
    for case in file.cases {
        let sessions: Vec<SessionRow> = case.sessions.iter().map(session).collect();
        let projects: Vec<Project> = case.projects.iter().map(project).collect();
        let sidebar = Sidebar::of(Input {
            sessions: &sessions,
            projects: &projects,
            arrangement: &case.arrangement,
            open: case.open.as_deref(),
            query: &case.query,
            now: case.now,
        });
        let shown = drawn(&sidebar);
        assert_eq!(shown, case.expect, "{}\n got {shown}\nwant {}", case.name, case.expect);
    }
}

/// A case's session over the defaults: a code session at rest in project `p`, titled with its id.
fn session(given: &Map<String, Value>) -> SessionRow {
    let mut row = json!({
        "kind": "code", "title": given["id"], "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": { "kind": "cloud" }, "org": null, "project": "p", "agent": "claude", "model": null, "parent": null,
        "archived": false,
    });
    let fields = row.as_object_mut().expect("an object");
    fields.extend(given.clone());
    serde_json::from_value(row).expect("a session row")
}

fn project(given: &Value) -> Project {
    let mut row = given.clone();
    row["org"] = Value::Null;
    serde_json::from_value(row).expect("a project")
}

/// The sidebar in the fixtures' short form: a field at its usual value is left out.
fn drawn(sidebar: &Sidebar) -> Value {
    let mut all = Map::new();
    all.insert("groups".into(), sidebar.groups.iter().map(group).collect());
    for (name, list) in [
        ("snoozed", &sidebar.snoozed),
        ("settled", &sidebar.settled),
        ("archived", &sidebar.archived),
    ] {
        put(
            &mut all,
            name,
            !list.is_empty(),
            list.iter().map(row).collect::<Value>(),
        );
    }
    put(&mut all, "needsYou", sidebar.needs_you > 0, sidebar.needs_you);
    all.into()
}

fn group(group: &Group) -> Value {
    let mut all = Map::new();
    all.insert("key".into(), group.key.clone().into());
    all.insert("rows".into(), group.rows.iter().map(row).collect());
    put(&mut all, "name", group.id == DEFAULT_SECTION, group.name.clone());
    put(&mut all, "pinned", group.pinned, true);
    put(&mut all, "folded", group.folded, true);
    put(&mut all, "mark", group.mark.is_some(), group.mark.map(mark));
    put(&mut all, "hidden", group.hidden > 0, group.hidden);
    all.into()
}

fn row(row: &Row) -> Value {
    let mut all = Map::new();
    all.insert("id".into(), row.id.clone().into());
    let kind = serde_json::to_value(&row.kind).expect("a kind");
    put(&mut all, "kind", row.kind != SessionKind::Code, kind);
    put(&mut all, "title", row.title.starts_with("New "), row.title.clone());
    put(&mut all, "depth", row.depth > 0, row.depth);
    put(&mut all, "mark", row.mark != Mark::Idle, mark(row.mark));
    put(&mut all, "state", row.state.is_some(), row.state);
    put(&mut all, "open", row.open, true);
    put(&mut all, "pinned", row.pinned, true);
    put(&mut all, "folded", row.folded, true);
    put(&mut all, "children", row.family.children > 0, row.family.children);
    put(&mut all, "needsYouBelow", row.family.needs_you_below, true);
    all.into()
}

fn put(all: &mut Map<String, Value>, name: &str, says: bool, value: impl Into<Value>) {
    if says {
        all.insert(name.into(), value.into());
    }
}

fn mark(mark: Mark) -> &'static str {
    match mark {
        Mark::Running => "running",
        Mark::You => "you",
        Mark::Failed => "failed",
        Mark::Idle => "idle",
        Mark::Background | Mark::BackgroundUnread | Mark::Scheduled | Mark::ScheduledUnread => {
            panic!("the protocol's rows do not say this yet")
        }
    }
}

macro_rules! plays {
    ($($name:ident: $file:literal,)*) => {$(
        #[test]
        fn $name() {
            play(include_str!(concat!("../fixtures/sidebar/", $file)));
        }
    )*};
}

plays! {
    rows_and_groups_keep_their_order: "order.json",
    a_long_group_shows_five: "limit.json",
    linked_sessions_nest_and_fold: "families.json",
    sections_take_whole_families: "sections.json",
    marks_say_what_a_session_needs: "state.json",
    sessions_put_aside_leave_their_group: "aside.json",
    a_search_looks_everywhere: "search.json",
}

#[test]
fn a_session_that_came_back_is_no_longer_put_aside() {
    let row = |given: Value| session(given.as_object().expect("an object"));
    let times = json!({ "createdAt": "2026-12-01T00:00:00Z", "updatedAt": "2026-12-01T00:00:00Z" });
    let with = |id: &str, field: &str, value: Value| {
        let mut given = times.clone();
        given["id"] = id.into();
        given[field] = value;
        row(given)
    };
    let mut arrangement: Arrangement = serde_json::from_value(json!({ "aside": {
        "asked": { "snoozedUntil": 9 }, "works": { "settled": true }, "rests": { "settled": true },
    } }))
    .expect("an arrangement");
    let rows = [
        with("asked", "openPrompts", 1.into()),
        with("works", "busy", true.into()),
        with("rests", "busy", false.into()),
        with("other", "busy", true.into()),
    ];
    assert!(arrangement.bring_back(&rows));
    assert_eq!(arrangement.aside.keys().collect::<Vec<_>>(), ["rests"]);
    assert!(!arrangement.bring_back(&rows));
}
