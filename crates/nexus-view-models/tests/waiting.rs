//! Plays `fixtures/waiting.json`: README.md in `fixtures/` describes a case.

use nexus_view_models::waiting::resume;
use serde::Deserialize;

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    held: Vec<bool>,
    #[serde(default)]
    working: bool,
    #[serde(default)]
    limited: bool,
    expect: Option<usize>,
}

#[test]
fn resume_shows_for_what_waits_for_the_person() {
    let file: File = serde_json::from_str(include_str!("../fixtures/waiting.json")).expect("a fixture file");
    assert!(!file.cases.is_empty());
    for case in file.cases {
        assert_eq!(
            resume(case.held, case.working, case.limited),
            case.expect,
            "{}",
            case.name
        );
    }
}
