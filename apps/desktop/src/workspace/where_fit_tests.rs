// Not `super::*`: GPUI's prelude brings its own `test` attribute.
use super::{CHIP_MAX, ICON_CHIP, SLACK, name_width, named};

#[test]
fn naming_a_menu_chip_adds_its_name_and_chevron() {
    // 8 + 14 + 6 + name + 6 + 14 + 8, less the 28 square.
    assert_eq!(name_width(80., true), 136. - ICON_CHIP);
    assert_eq!(name_width(80., false), 116. - ICON_CHIP);
}

#[test]
fn a_long_name_adds_no_more_than_the_widest_chip() {
    assert_eq!(name_width(1_000., true), CHIP_MAX - ICON_CHIP);
}

#[test]
fn a_full_left_half_drops_the_name_first() {
    assert!(!named(true, 0., 80.));
    assert!(named(true, 1., 80.));
}

#[test]
fn the_name_comes_back_only_with_room_and_slack() {
    assert!(!named(false, 80., 80.), "exactly its width: it stays an icon");
    assert!(!named(false, 80. + SLACK - 1., 80.));
    assert!(named(false, 80. + SLACK, 80.));
}

#[test]
fn coming_back_does_not_flicker() {
    // Named again with the least room it needs, the spacer still has SLACK past its minimum, so the name stays.
    let extra = 120.;
    let spare = extra + SLACK;
    assert!(named(false, spare, extra));
    assert!(named(true, spare - extra, extra));
}
