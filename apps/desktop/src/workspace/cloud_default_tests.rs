use core::prelude::v1::test;

use super::*;

#[test]
fn only_a_checked_setup_runs_in_the_cloud_by_default() {
    assert_eq!(default_for(false, Some(SetupStatus::Ok), false), RunDefault::Cloud);
    for status in [
        None,
        Some(SetupStatus::Unknown),
        Some(SetupStatus::Verifying),
        Some(SetupStatus::Failed),
    ] {
        assert_eq!(
            default_for(false, status, false),
            RunDefault::Here(Why::NotReady),
            "{status:?}"
        );
    }
}

#[test]
fn offline_and_a_kept_pick_run_here() {
    assert_eq!(
        default_for(true, Some(SetupStatus::Ok), false),
        RunDefault::Here(Why::Offline),
        "nothing starts in the cloud offline, and nothing waits to"
    );
    assert_eq!(
        default_for(false, Some(SetupStatus::Ok), true),
        RunDefault::Here(Why::Kept)
    );
    assert_eq!(
        default_for(true, Some(SetupStatus::Ok), true),
        RunDefault::Here(Why::Kept),
        "the person's pick wins"
    );
}

#[test]
fn the_chip_names_the_project() {
    let project = InProject {
        id: "prj_abcdefabcdef".into(),
        name: "Checkout".into(),
        repo: None,
        keys: Vec::new(),
    };
    assert_eq!(chip_label(&project), "Checkout's default");
    assert!(why_line(Why::NotReady).contains("setup"));
    assert!(why_line(Why::Offline).contains("reached"));
}
