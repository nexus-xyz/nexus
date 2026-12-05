use super::*;

fn section(id: &str, name: &str) -> Section {
    Section {
        id: id.into(),
        name: name.into(),
    }
}

fn sections() -> Vec<Section> {
    vec![section("week", "This week"), section("default", "General")]
}

#[test]
fn only_a_session_with_a_repository_shows_the_chip() {
    assert!(shows(false, true));
    // No project, or a plain project: no chip.
    assert!(!shows(true, false));
    assert!(!shows(true, true));
    // A project still to pick: nothing to file yet.
    assert!(!shows(false, false));
}

#[test]
fn the_chip_names_the_picked_section_or_none() {
    let sections = sections();
    assert_eq!(chip_label(&sections, Some("week")), "This week");
    assert_eq!(chip_label(&sections, None), NO_SECTION);
    // A section deleted while New session was open picks none.
    assert_eq!(chip_label(&sections, Some("gone")), NO_SECTION);
}

#[test]
fn the_menu_lists_the_sections_then_the_project() {
    let sections = sections();
    let rows = choices(&sections, Some("week"), "nexus");
    assert_eq!(
        rows,
        vec![
            Choice {
                id: Some("week".into()),
                name: "This week".into(),
                picked: true,
            },
            Choice {
                id: Some("default".into()),
                name: "General".into(),
                picked: false,
            },
            Choice {
                id: None,
                name: "nexus".into(),
                picked: false,
            },
        ]
    );
}

#[test]
fn with_no_section_picked_the_project_is_checked() {
    let sections = sections();
    for pending in [None, Some("gone")] {
        let rows = choices(&sections, pending, "nexus");
        let checked: Vec<_> = rows.iter().filter(|row| row.picked).collect();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].id, None);
    }
}
