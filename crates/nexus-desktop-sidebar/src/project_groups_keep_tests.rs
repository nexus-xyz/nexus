use super::*;

fn names(groups: &Groups) -> Vec<&str> {
    groups.sections.iter().map(|section| section.name.as_str()).collect()
}

/// #2374: the window's section, pin, hide and order changes since its last read apply on the groups read now, and the
/// keys it left as read keep the new read's values.
#[test]
fn the_windows_changes_since_its_read_apply_on_the_groups_read_now() {
    let mut read = Groups::default();
    let kept = read.add_section("Kept", 1);
    let renamed = read.add_section("Old name", 2);
    let removed = read.add_section("Removed", 3);
    read.set_gateway_pin("g-pinned", true);
    read.set_gateway_pin("g-left", true);

    // The window, since its read: a new section, a rename, a removed section, an unpin, a hide and a dragged order.
    let mut mine = read.clone();
    let added = mine.add_section("Added", 4);
    assert!(mine.rename_section(&renamed, "New name"));
    assert!(mine.remove_section(&removed).is_some());
    mine.set_gateway_pin("g-pinned", false);
    mine.set_gateway_hidden("g-hidden", true);
    mine.set_mixed_order(vec![added.clone(), kept.clone()]);

    // The groups read now: a rename's move brought a project, a pin and a section.
    let mut now = read.clone();
    now.add("Moved project", 5);
    now.set_gateway_pin("g-moved", true);
    let moved = now.add_section("Moved section", 6);

    now.keep_changes(&read, &mine);

    // No section moved, so the new read's order stays, and the window's new section goes at the end.
    assert_eq!(names(&now), ["Kept", "New name", "Moved section", "Added"]);
    assert!(now.sections.iter().all(|section| section.id != removed));
    assert!(now.sections.iter().any(|section| section.id == moved));
    assert_eq!(now.gateway_pins.get("g-pinned"), Some(&false));
    assert_eq!(
        now.gateway_pins.get("g-left"),
        Some(&true),
        "a key the window left keeps its value"
    );
    assert_eq!(now.gateway_pins.get("g-moved"), Some(&true), "the read's own key stays");
    assert!(now.gateway_hidden.contains("g-hidden"));
    assert_eq!(now.mixed_order, [added, kept]);
    assert_eq!(now.projects.len(), 1, "the moved project stays");
}

/// A section the window dragged takes the window's order; a section only the new read has follows.
#[test]
fn a_section_the_window_moved_takes_the_windows_order() {
    let mut read = Groups::default();
    let first = read.add_section("First", 1);
    let second = read.add_section("Second", 2);
    let mut mine = read.clone();
    mine.set_section_order(&[second, first]);
    let mut now = read.clone();
    now.add_section("Moved", 3);

    now.keep_changes(&read, &mine);

    assert_eq!(names(&now), ["Second", "First", "Moved"]);
}

/// No change since the read leaves the groups read now as they are.
#[test]
fn no_change_since_the_read_keeps_the_groups_read_now() {
    let mut read = Groups::default();
    read.add_section("Kept", 1);
    let mut now = read.clone();
    now.add_section("Moved", 2);
    now.set_gateway_pin("g-moved", true);
    let expected = now.clone();
    now.keep_changes(&read, &read.clone());
    assert_eq!(now, expected);
}
