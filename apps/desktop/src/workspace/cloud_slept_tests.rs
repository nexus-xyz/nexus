use core::prelude::v1::test;

use nexus_client::cloud_keep_awake::{Machine, Slept, Why};

use super::{Notice, notice};

fn slept(label: &str, why: Option<Why>) -> Machine {
    Machine {
        id: "m1".into(),
        state: "sleeping".into(),
        stop_reason: Some("idle".into()),
        sleeping_since: Some("2026-12-21T14:05:00Z".into()),
        slept_while: vec![Slept {
            kind: "command".into(),
            label: label.into(),
            why,
        }],
        ..Machine::default()
    }
}

fn at(_: &str) -> Option<String> {
    Some("14:05".into())
}

#[test]
fn a_command_past_its_limit_names_the_limit_in_hours() {
    assert_eq!(
        notice(&slept("cargo test", Some(Why::Limit)), 240, at),
        Some(Notice {
            title: "The machine slept at 14:05 while cargo test ran".into(),
            reason: "It passed the 4-hour limit for background tasks.".into(),
        })
    );
    let odd = notice(&slept("cargo test", Some(Why::Limit)), 90, at).unwrap();
    assert_eq!(odd.reason, "It passed the 90-minute limit for background tasks.");
}

#[test]
fn work_whose_switch_is_off_says_so_and_an_unnamed_one_reads_its_kind() {
    let off = notice(&slept("", Some(Why::Off)), 240, |_| None).unwrap();
    assert_eq!(off.title, "The machine slept while command ran");
    assert_eq!(off.reason, "Your settings don't let this keep a machine awake.");
}

#[test]
fn no_notice_without_work_that_slept_or_for_a_stop_that_was_not_idle() {
    let mut machine = slept("cargo test", Some(Why::Limit));
    machine.stop_reason = Some("user".into());
    assert_eq!(notice(&machine, 240, at), None);
    let mut machine = slept("cargo test", Some(Why::Limit));
    machine.slept_while.clear();
    assert_eq!(notice(&machine, 240, at), None);
}
