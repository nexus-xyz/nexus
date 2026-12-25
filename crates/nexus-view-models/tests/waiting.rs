//! Plays `fixtures/waiting.json`: README.md in `fixtures/` describes a case.

use nexus_protocol::session::HeldBy;
use nexus_view_models::waiting::{goes_with_resume, resume};
use serde::Deserialize;

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    held: Vec<bool>,
    #[serde(default, rename = "heldBy")]
    held_by: Vec<Option<HeldBy>>,
    goes: Option<Vec<bool>>,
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
        let by = |at: usize| case.held_by.get(at).and_then(Option::as_ref);
        let held = case.held.iter().enumerate();
        let goes: Vec<bool> = held.map(|(at, held)| goes_with_resume(*held, by(at))).collect();
        if let Some(wanted) = &case.goes {
            assert_eq!(&goes, wanted, "{}", case.name);
        }
        assert_eq!(resume(goes, case.working, case.limited), case.expect, "{}", case.name);
    }
}
