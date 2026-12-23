use super::*;

fn saved(cron: Option<&str>, every_seconds: Option<u64>) -> TriggerSchedule {
    TriggerSchedule {
        every_seconds,
        cron: cron.map(String::from),
        timezone: "Europe/Lisbon".into(),
    }
}

#[test]
fn every_mode_writes_one_cron_line() {
    let mut draft = ScheduleDraft::new("Europe/Lisbon");
    assert_eq!(draft.line(), Ok("0 9 * * 1-5".into()));
    draft.days = [true; 7];
    draft.at = "16:30".into();
    assert_eq!(draft.line(), Ok("30 16 * * *".into()));
    draft.days = [false, true, false, false, true, false, false];
    assert_eq!(draft.line(), Ok("30 16 * * 1,4".into()));
    draft.mode = Mode::Monthly;
    draft.day_of_month = 31;
    assert_eq!(draft.line(), Ok("30 16 31 * *".into()));
    draft.mode = Mode::Hourly;
    for (every, line) in [(15, "*/15 * * * *"), (60, "0 * * * *"), (180, "0 */3 * * *")] {
        draft.every = every;
        assert_eq!(draft.line(), Ok(line.into()));
    }
}

#[test]
fn a_draft_says_what_to_fix() {
    let mut draft = ScheduleDraft::new("UTC");
    draft.days = [false; 7];
    assert_eq!(draft.check(RUNS_PER_HOUR), Err(ScheduleError::NoDay));
    draft.days[1] = true;
    draft.at = "9am".into();
    assert_eq!(draft.check(RUNS_PER_HOUR), Err(ScheduleError::BadTime));
    draft.switch(Mode::Cron);
    draft.cron = "0 25 * * 1-5".into();
    let error = draft.check(RUNS_PER_HOUR).expect_err("refused");
    assert_eq!(error.part(), Some(CronPart::Hour));
    draft.cron = "*/2 * * * *".into();
    let error = draft.check(RUNS_PER_HOUR).expect_err("refused");
    assert_eq!(error.line(), "That runs 30 times an hour. This bot can run 20.");
    draft.cron = "*/3 * * * *".into();
    assert!(
        draft.check(RUNS_PER_HOUR).is_ok(),
        "20 an hour is the limit, not over it"
    );
}

#[test]
fn cron_mode_starts_from_the_friendly_line() {
    let mut draft = ScheduleDraft::new("UTC");
    draft.at = "08:15".into();
    draft.switch(Mode::Cron);
    assert_eq!(draft.cron, "15 8 * * 1-5");
    draft.cron = "0 9 * * MON".into();
    assert_eq!(
        draft.schedule(RUNS_PER_HOUR).expect("saves").cron.as_deref(),
        Some("0 9 * * 1"),
        "names go to Gateway as numbers"
    );
}

#[test]
fn a_saved_schedule_opens_in_the_mode_that_wrote_it() {
    let days = ScheduleDraft::from_schedule(&saved(Some("30 16 * * 1,4"), None));
    assert_eq!((days.mode, days.at.as_str()), (Mode::OnDays, "16:30"));
    assert_eq!(days.days, [false, true, false, false, true, false, false]);
    let weekdays = ScheduleDraft::from_schedule(&saved(Some("0 9 * * 1-5"), None));
    assert_eq!(weekdays.mode, Mode::OnDays);
    let monthly = ScheduleDraft::from_schedule(&saved(Some("0 10 1 * *"), None));
    assert_eq!((monthly.mode, monthly.day_of_month), (Mode::Monthly, 1));
    let hourly = ScheduleDraft::from_schedule(&saved(Some("0 */2 * * *"), None));
    assert_eq!((hourly.mode, hourly.every), (Mode::Hourly, 120));
    let odd = ScheduleDraft::from_schedule(&saved(Some("30 8-18/2 * * 1-5"), None));
    assert_eq!((odd.mode, odd.cron.as_str()), (Mode::Cron, "30 8-18/2 * * 1-5"));
    let old = ScheduleDraft::from_schedule(&saved(None, Some(3600)));
    assert_eq!(
        (old.mode, old.every, old.line()),
        (Mode::Hourly, 60, Ok("0 * * * *".into()))
    );
    assert_eq!(old.timezone, "Europe/Lisbon");
}

#[test]
fn the_reading_lists_three_runs_in_the_schedule_zone_and_here() {
    let cron = ScheduleDraft::new("UTC").check(RUNS_PER_HOUR).expect("checks");
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-15T10:42:00Z")
        .expect("a time")
        .with_timezone(&chrono::Utc);
    let read = reading(&cron, "UTC", "UTC", now);
    assert_eq!(read.title, "Weekdays at 09:00");
    assert_eq!(
        read.next,
        "Next: Wed, Dec 16, 09:00 · Thu, Dec 17, 09:00 · Fri, Dec 18, 09:00"
    );
    assert_eq!(read.here, "", "this computer is in the schedule's zone");
    // A schedule in New York (05:42 there now), read on a computer in Lisbon: the same runs, five hours later on its
    // clock.
    let away = reading(&cron, "America/New_York", "Europe/Lisbon", now);
    assert_eq!(away.next, "Next: Today 09:00 · Wed, Dec 16, 09:00 · Thu, Dec 17, 09:00");
    assert_eq!(
        away.here,
        "Here (Europe/Lisbon): Today 14:00 · Wed, Dec 16, 14:00 · Thu, Dec 17, 14:00"
    );
    assert_eq!(reading(&cron, "Mars/Olympus", "UTC", now).next, "");
}
