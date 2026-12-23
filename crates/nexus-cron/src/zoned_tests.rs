use chrono::{DateTime, Utc};

use super::zone;
use crate::Cron;

fn utc(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text).expect("a time").with_timezone(&Utc)
}

/// The next `count` runs of `line` in `zone` after `after`, as UTC times.
fn runs(line: &str, zone_name: &str, after: &str, count: usize) -> Vec<String> {
    let tz = zone(zone_name).expect("a zone");
    Cron::parse(line)
        .expect("reads")
        .next_runs_in(&tz, utc(after), count)
        .into_iter()
        .map(|run| run.with_timezone(&Utc).format("%Y-%m-%d %H:%M").to_string())
        .collect()
}

#[test]
fn a_zone_is_an_iana_name() {
    assert_eq!(
        zone(" Europe/Lisbon ").map(|zone| zone.name().to_string()),
        Ok("Europe/Lisbon".into())
    );
    assert_eq!(zone("UTC").map(|zone| zone.name().to_string()), Ok("UTC".into()));
    assert!(zone("").is_err());
    assert!(zone("Mars/Olympus").expect_err("refused").contains("Mars/Olympus"));
    assert!(zone("+03:00").is_err());
}

/// New York springs forward on 2026-03-08: 02:00 EST becomes 03:00 EDT, so 02:30 does not exist that day.
#[test]
fn a_time_in_the_spring_forward_gap_runs_once_right_after_it() {
    assert_eq!(
        runs("30 2 * * *", "America/New_York", "2026-03-07T12:00:00Z", 2),
        ["2026-03-08 07:00", "2026-03-09 06:30"],
        "03:00 EDT on the day of the change, then 02:30 EDT"
    );
    // Two times in the same gap make one run.
    assert_eq!(
        runs("0,30 2 * * *", "America/New_York", "2026-03-07T12:00:00Z", 3),
        ["2026-03-08 07:00", "2026-03-09 06:00", "2026-03-09 06:30"]
    );
}

/// New York falls back on 2026-11-01: 02:00 EDT becomes 01:00 EST, so 01:00 to 01:59 happen twice.
#[test]
fn a_time_in_the_fall_back_repeat_runs_once() {
    assert_eq!(
        runs("30 1 * * *", "America/New_York", "2026-10-31T12:00:00Z", 2),
        ["2026-11-01 05:30", "2026-11-02 06:30"],
        "01:30 EDT, the first of the two, then 01:30 EST the next day"
    );
    assert_eq!(
        runs("*/30 1 * * *", "America/New_York", "2026-10-31T12:00:00Z", 3),
        ["2026-11-01 05:00", "2026-11-01 05:30", "2026-11-02 06:00"]
    );
    // A line every 15 minutes runs at each wall-clock slot of the repeated hour once, summer time, then goes on at
    // 02:00 winter time: no slot is skipped and none runs twice.
    assert_eq!(
        runs("*/15 * * * *", "America/New_York", "2026-11-01T04:50:00Z", 6),
        [
            "2026-11-01 05:00",
            "2026-11-01 05:15",
            "2026-11-01 05:30",
            "2026-11-01 05:45",
            "2026-11-01 07:00",
            "2026-11-01 07:15"
        ]
    );
    // From inside the second 01:xx, the repeated times already ran.
    assert_eq!(
        runs("30 1 * * *", "America/New_York", "2026-11-01T06:10:00Z", 1),
        ["2026-11-02 06:30"]
    );
}

/// The runs are instants of the schedule's own zone: whatever zone the computer moves to, they stay at 09:00 Tokyo
/// time, and only the computer's clock reading of them changes.
#[test]
fn the_runs_keep_the_schedule_zone_when_the_computer_zone_changes() {
    let tokyo = zone("Asia/Tokyo").expect("a zone");
    let cron = Cron::parse("0 9 * * 1-5").expect("reads");
    let runs = cron.next_runs_in(&tokyo, utc("2026-03-05T00:00:00Z"), 3);
    for run in &runs {
        assert_eq!(run.format("%a %H:%M").to_string().get(4..), Some("09:00"));
    }
    let read_in = |computer: &str| -> Vec<String> {
        let here = zone(computer).expect("a zone");
        runs.iter()
            .map(|run| here.at(run.with_timezone(&Utc)).format("%a %H:%M").to_string())
            .collect()
    };
    assert_eq!(read_in("Europe/Lisbon"), ["Fri 00:00", "Mon 00:00", "Tue 00:00"]);
    // New York springs forward on Sunday 2026-03-08, between the first run and the second: its reading of them moves
    // an hour, and the runs stay where they were.
    assert_eq!(read_in("America/New_York"), ["Thu 19:00", "Sun 20:00", "Mon 20:00"]);
}

#[test]
fn day_31_and_february_fall_only_where_the_month_has_them() {
    assert_eq!(
        runs("0 9 31 * *", "Europe/Lisbon", "2026-01-15T00:00:00Z", 3),
        ["2026-01-31 09:00", "2026-03-31 08:00", "2026-05-31 08:00"],
        "no 31st in February or April; Lisbon is UTC+1 in summer"
    );
    assert_eq!(
        runs("0 9 29 2 *", "UTC", "2026-01-01T00:00:00Z", 2),
        ["2028-02-29 09:00", "2032-02-29 09:00"]
    );
    assert_eq!(
        runs("0 9 28-31 2 *", "UTC", "2027-02-27T00:00:00Z", 2),
        ["2027-02-28 09:00", "2028-02-28 09:00"]
    );
}

/// Both day fields set: a day matches either. 2026-03-01 is a Sunday.
#[test]
fn a_day_of_month_and_a_weekday_together_match_either() {
    assert_eq!(
        runs("0 9 1 * 1", "UTC", "2026-02-25T00:00:00Z", 3),
        ["2026-03-01 09:00", "2026-03-02 09:00", "2026-03-09 09:00"]
    );
    // One day field left `*`: the other alone decides.
    assert_eq!(
        runs("0 9 * * 1", "UTC", "2026-02-25T00:00:00Z", 1),
        ["2026-03-02 09:00"]
    );
}
