use super::*;

const MIN: i64 = 60_000;
const NOW: i64 = 1_800_000_000_000;

fn awake() -> (tempfile::TempDir, MachineAwake) {
    let dir = tempfile::tempdir().expect("temp dir");
    let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
    (dir, awake)
}

#[test]
fn a_question_counts_as_work_for_the_chosen_wait_then_as_idle() {
    let default = Settings::default();
    assert!(default.answer_counts(NOW, NOW + 59 * MIN));
    assert!(!default.answer_counts(NOW, NOW + 60 * MIN));
    let none = Settings::with_answer_wait(Some(0)).expect("0 is allowed");
    assert!(!none.answer_counts(NOW, NOW));
    let long = Settings::with_answer_wait(Some(240)).expect("240 is allowed");
    assert!(long.answer_counts(NOW, NOW + 239 * MIN));
    assert!(Settings::with_answer_wait(Some(241)).is_err());
}

#[test]
fn a_hold_lasts_at_most_eight_hours_and_a_shorter_one_never_ends_it_sooner() {
    let (_dir, awake) = awake();
    let day = Duration::from_secs(24 * 60 * 60);
    let hold = awake.keep_awake(day, HeldBy::Person, "", "", NOW).expect("held");
    assert_eq!(hold.until, NOW + 8 * 60 * MIN);
    let shorter = awake
        .keep_awake(Duration::from_secs(600), HeldBy::Agent, "build", "s1", NOW + MIN)
        .expect("kept");
    assert_eq!(shorter, hold, "the person's longer hold stays");
    assert!(awake.keep_awake(Duration::ZERO, HeldBy::Agent, "", "s1", NOW).is_err());
}

#[test]
fn a_hold_ends_by_itself_or_when_the_person_lets_the_machine_sleep() {
    let (_dir, awake) = awake();
    awake
        .keep_awake(Duration::from_secs(3600), HeldBy::Agent, "deploy", "s1", NOW)
        .expect("held");
    assert!(awake.hold(NOW + 59 * MIN).is_some());
    assert_eq!(awake.hold(NOW + 60 * MIN), None, "it ended at its time");
    let ended = awake.release(NOW + 10 * MIN).expect("released");
    assert_eq!(ended.map(|hold| hold.reason), Some("deploy".into()));
    assert_eq!(awake.hold(NOW + 11 * MIN), None);
    assert_eq!(awake.release(NOW + 12 * MIN).expect("nothing to release"), None);
}

#[test]
fn the_hold_and_the_settings_outlast_a_restart() {
    let (dir, awake) = awake();
    let settings = Settings::with_answer_wait(Some(15)).expect("valid");
    awake.set_settings(settings).expect("saved");
    let hold = awake
        .keep_awake(Duration::from_secs(3600), HeldBy::Person, "", "", NOW)
        .expect("held");
    let again = MachineAwake::load(&dir.path().join("keep-awake.json"));
    assert_eq!(again.settings(), settings);
    assert_eq!(again.hold(NOW), Some(hold));
}

#[test]
fn gateways_settings_replace_the_machines_answer_wait_and_outlast_a_restart() {
    let (dir, awake) = awake();
    awake
        .set_settings(Settings::with_answer_wait(Some(15)).expect("valid"))
        .expect("saved");
    let cloud = CloudSettings {
        answer_wait_minutes: 90,
        ..CloudSettings::default()
    };
    assert!(awake.apply_cloud_settings(Some(cloud)).expect("applied"));
    assert!(!awake.apply_cloud_settings(Some(cloud)).expect("applied"), "no change");
    assert_eq!(awake.applied_settings().answer_wait_minutes, Some(90));
    let again = MachineAwake::load(&dir.path().join("keep-awake.json"));
    assert_eq!(again.cloud_settings(), Some(cloud));
    // An older Gateway's answer has none: the machine's own wait applies again.
    assert!(again.apply_cloud_settings(None).expect("applied"));
    assert_eq!(again.applied_settings().answer_wait_minutes, Some(15));
}

#[test]
fn a_session_hold_lasts_while_its_session_is_open_and_at_most_the_machine_limit() {
    let (dir, awake) = awake();
    awake
        .apply_cloud_settings(Some(CloudSettings {
            machine_hold_minutes: 60,
            ..CloudSettings::default()
        }))
        .expect("applied");
    let held = awake.hold_session("s1", NOW).expect("held");
    assert_eq!(held.ends_at, NOW + 60 * MIN);
    awake.hold_session("s2", NOW).expect("held");
    // A restart keeps them.
    let awake = MachineAwake::load(&dir.path().join("keep-awake.json"));
    let claims = awake.session_claims(NOW + MIN, |_| true);
    assert_eq!(claims.len(), 2);
    assert_eq!(
        (claims[0].work, claims[0].since, claims[0].until),
        (crate::lease::Work::SessionHold, Some(NOW), Some(NOW + 60 * MIN))
    );
    // s2 was archived: its hold goes for good.
    let claims = awake.session_claims(NOW + 2 * MIN, |session| session == "s1");
    assert_eq!(claims.len(), 1);
    assert_eq!(awake.session_holds(NOW + 2 * MIN).len(), 1);
    // At the machine limit, s1's hold ends too.
    assert!(awake.session_claims(NOW + 60 * MIN, |_| true).is_empty());
    assert!(awake.session_holds(NOW).is_empty());
    assert!(!awake.release_session("s1").expect("released"));
}

#[test]
fn a_hold_that_cannot_be_saved_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let awake = MachineAwake::load(&dir.path().join("missing-folder").join("keep-awake.json"));
    assert!(
        awake
            .keep_awake(Duration::from_secs(60), HeldBy::Person, "", "", NOW)
            .is_err()
    );
    assert_eq!(awake.hold(NOW), None);
}
