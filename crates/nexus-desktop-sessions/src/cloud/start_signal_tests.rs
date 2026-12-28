//! The start's signal mapping and its step line, against no Gateway and no machine.

use std::time::Duration;

use nexus_desktop_core::signals;

use super::*;

fn laps(steps: &[(&'static str, u64)]) -> Vec<(&'static str, Duration)> {
    steps
        .iter()
        .map(|(name, seconds)| (*name, Duration::from_secs(*seconds)))
        .collect()
}

fn fast() -> Vec<(&'static str, Duration)> {
    laps(&[("create", 4), ("machine", 20), ("running", 30), ("session", 2)])
}

#[test]
fn a_failed_start_names_the_step() {
    assert_eq!(
        signal(&fast(), Some(("running", None))),
        Some((FAILED, "running".into()))
    );
}

#[test]
fn a_failed_start_adds_gateways_code() {
    assert_eq!(
        signal(&fast(), Some(("create", Some("github_connection_required")))),
        Some((FAILED, "create.github_connection_required".into()))
    );
}

#[test]
fn a_gateway_code_that_is_no_name_leaves_the_step_alone() {
    assert_eq!(
        signal(&fast(), Some(("create", Some("Not A Code")))),
        Some((FAILED, "create".into()))
    );
    assert_eq!(
        signal(&fast(), Some(("create", Some("")))),
        Some((FAILED, "create".into()))
    );
}

#[test]
fn a_code_that_makes_no_fitting_name_leaves_the_step_alone() {
    let long = "a".repeat(60);
    assert_eq!(
        signal(&fast(), Some(("running", Some(long.as_str())))),
        Some((FAILED, "running".into()))
    );
    let fitting = "a".repeat(50);
    assert_eq!(
        signal(&fast(), Some(("running", Some(fitting.as_str())))),
        Some((FAILED, format!("running.{fitting}")))
    );
}

#[test]
fn a_failed_start_records_even_when_it_was_slow() {
    let slow = laps(&[("create", 300)]);
    assert_eq!(signal(&slow, Some(("machine", None))), Some((FAILED, "machine".into())));
}

#[test]
fn a_start_past_the_threshold_names_its_slowest_step() {
    let slow = laps(&[("create", 5), ("machine", 70), ("running", 10)]);
    assert_eq!(signal(&slow, None), Some((SLOW_START, "machine".into())));
}

#[test]
fn a_start_within_the_threshold_records_nothing() {
    assert_eq!(signal(&fast(), None), None);
    assert_eq!(signal(&laps(&[("create", 60)]), None), None);
    let slow = laps(&[("create", 59), ("machine", 2)]);
    assert_eq!(signal(&slow, None), Some((SLOW_START, "create".into())));
}

#[test]
fn a_slow_step_names_a_name_the_contract_takes() {
    let (_, code) = signal(&laps(&[("create", 61)]), None).expect("a slow start records");
    assert_eq!(signals::name(&code), code);
}

#[test]
fn a_start_names_each_step_and_the_total() {
    let mut clock = StartClock::new();
    clock.lap("create");
    clock.lap("machine");
    clock.lap("running");
    clock.lap("session");
    let line = clock.line();
    assert!(line.starts_with("cloud start: create "), "{line}");
    for step in ["machine ", "running ", "session "] {
        assert!(line.contains(step), "{line}");
    }
    assert!(line.contains("; first message in "), "{line}");
}

#[test]
fn a_failed_step_ends_the_step_and_goes_back() {
    let mut clock = StartClock::new();
    let result = clock.step("create", Err::<(), String>("refused".to_string()));
    assert_eq!(result, Err("refused".to_string()));
    assert!(clock.line().starts_with("cloud start: create "), "{}", clock.line());
}

fn api(status: u16, code: &str) -> nexus_cloud::Error {
    nexus_cloud::Error::Api {
        status,
        code: code.into(),
        message: String::new(),
    }
}

/// A refused create logs as a refusal with Gateway's code; a create Gateway may still make, or that got no answer (a
/// 504, the network), logs as unconfirmed; a later step that failed logs as failed. None reads as a start that worked
/// (#2260).
#[test]
fn a_refusal_and_a_failed_step_log_as_what_they_are() {
    let logged = |clock: &StartClock| clock.written().last().cloned().unwrap_or_default();

    let mut clock = StartClock::new();
    let result = clock.step_create::<()>(Err(api(409, "repo_setup_unavailable")));
    assert!(result.is_err(), "the create's error goes back");
    let refused = logged(&clock);
    assert!(
        refused.starts_with("cloud start refused at create (repo_setup_unavailable): create "),
        "{refused}"
    );
    assert!(!refused.contains("first message"), "{refused}");

    for (error, code) in [
        (api(409, "idempotency_in_progress"), " (idempotency_in_progress)"),
        (api(504, "gateway_timeout"), " (gateway_timeout)"),
        (api(504, ""), ""),
        (nexus_cloud::Error::Network("reset".into()), ""),
    ] {
        let mut clock = StartClock::new();
        let _ = clock.step_create::<()>(Err(error));
        let pending = logged(&clock);
        assert!(
            pending.starts_with(&format!("cloud start unconfirmed at create{code}: ")),
            "{pending}"
        );
    }

    let mut clock = StartClock::new();
    clock.lap("create");
    let _ = clock.step::<()>("running", Err("The machine did not answer.".into()));
    let failed = logged(&clock);
    assert!(failed.starts_with("cloud start failed at running: create "), "{failed}");
    assert!(!failed.contains("first message"), "{failed}");
    assert_eq!(clock.written().len(), 1, "one line per start");
}

#[test]
fn a_failed_step_with_no_result_ends_the_step() {
    let mut clock = StartClock::new();
    clock.failed("files", None);
    assert!(clock.line().starts_with("cloud start: files "), "{}", clock.line());
}

#[test]
fn a_working_step_ends_the_step_and_keeps_its_answer() {
    let mut clock = StartClock::new();
    let result: Result<u8, String> = clock.step("machine", Ok(3));
    assert_eq!(result, Ok(3));
    assert!(clock.line().starts_with("cloud start: machine "), "{}", clock.line());
}

#[test]
fn a_start_the_person_ended_records_nothing() {
    let mut clock = StartClock::new();
    let result: Result<u8, String> = clock.step("running", Err(super::super::ENDED.to_string()));
    assert_eq!(result, Err(super::super::ENDED.to_string()));
    assert_eq!(clock.recorded.get(), 0);
}

#[test]
fn a_failed_step_records_once() {
    let mut clock = StartClock::new();
    let _: Result<u8, String> = clock.step("running", Err("The machine did not answer.".into()));
    assert_eq!(clock.recorded.get(), 1);
}

#[test]
fn a_gateway_code_with_the_separator_leaves_the_step_alone() {
    assert_eq!(
        signal(&fast(), Some(("create", Some("repo.not.found")))),
        Some((FAILED, "create".into()))
    );
}
