//! How `nexus schedules` shows a scheduled session: its times in words, a time in this computer's zone with the
//! zone's name, and the stable JSON of `list --json` and `history --json`. Pure functions over a time zone, so the
//! tests give a fixed one and the command gives this computer's ([`chrono::Local`]).

use chrono::{TimeZone, Utc};
use nexus_workbench::schedules::When;
use nexus_workbench::schedules::when::next_after;
use serde_json::{Value, json};

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// A schedule's times in words: "every 2 hours", "weekdays at 09:00 Europe/Lisbon", "only when started".
pub fn when_text(when: &When, zone: &str) -> String {
    match when {
        When::Manual => "only when started (Run now or its webhook)".into(),
        When::Interval { minutes } => format!("every {}", span(*minutes)),
        When::Weekly { days, minute } => format!("{} at {:02}:{:02} {zone}", days_text(days), minute / 60, minute % 60),
    }
}

fn span(minutes: u32) -> String {
    let count = |n: u32, unit: &str| {
        if n == 1 {
            format!("1 {unit}")
        } else {
            format!("{n} {unit}s")
        }
    };
    match (minutes / 60, minutes % 60) {
        (0, minutes) => count(minutes, "minute"),
        (hours, 0) if hours % 24 == 0 => count(hours / 24, "day"),
        (hours, 0) => count(hours, "hour"),
        (hours, minutes) => format!("{} {}", count(hours, "hour"), count(minutes, "minute")),
    }
}

fn days_text(days: &[u8]) -> String {
    match days {
        [0, 1, 2, 3, 4, 5, 6] => "every day".into(),
        [1, 2, 3, 4, 5] => "weekdays".into(),
        [0, 6] => "weekends".into(),
        days => days
            .iter()
            .filter_map(|day| DAYS.get(usize::from(*day)))
            .copied()
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// A time (epoch milliseconds) in `tz`, with the zone's name: "Tue Dec 22, 09:00 Europe/Lisbon". Without a name,
/// the offset from UTC: "Tue Dec 22, 09:00 +00:00".
pub fn at_text<Tz: TimeZone>(ms: i64, tz: &Tz, zone: Option<&str>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let Some(time) = tz.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    match zone {
        Some(zone) => format!("{} {zone}", time.format("%a %b %-d, %H:%M")),
        None => time.format("%a %b %-d, %H:%M %:z").to_string(),
    }
}

/// The zone's name the app answered, or this computer's offset from UTC.
pub fn zone_label<Tz: TimeZone>(zone: Option<&str>, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match zone {
        Some(zone) => zone.to_string(),
        None => tz.from_utc_datetime(&Utc::now().naive_utc()).format("%:z").to_string(),
    }
}

/// A schedule's times, read from what the app answered. None: the app's answer has none this CLI knows.
pub fn when_of(schedule: &Value) -> Option<When> {
    serde_json::from_value(schedule["when"].clone()).ok()
}

/// When `schedule` would run next if it were turned on at `now`: what the app computes on the save. None: it runs only
/// when started.
pub fn next_if_on<Tz: TimeZone>(schedule: &Value, now: i64, tz: &Tz) -> Option<i64> {
    let anchor = schedule["anchor"].as_i64().unwrap_or(now);
    next_after(&when_of(schedule)?, anchor, now, tz)
}

/// A schedule's next run in words: its time, "off" or "only when started".
pub fn next_text<Tz: TimeZone>(schedule: &Value, tz: &Tz, zone: Option<&str>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match (schedule["enabled"].as_bool(), schedule["nextRunAt"].as_i64()) {
        (Some(false), _) => "off".into(),
        (_, Some(at)) => at_text(at, tz, zone),
        (_, None) => "only when started".into(),
    }
}

/// One run as `history --json` gives it: its time (epoch milliseconds, and local with the zone's name), what started
/// it, how it went, and the session it started or why not.
pub fn run_json<Tz: TimeZone>(run: &Value, tz: &Tz, zone: Option<&str>) -> Value
where
    Tz::Offset: std::fmt::Display,
{
    let at = run["at"].as_i64().unwrap_or_default();
    json!({
        "at": at,
        "atLocal": at_text(at, tz, zone),
        "trigger": run["trigger"],
        "status": run["status"],
        "sessionId": run["threadId"],
        "note": run["note"],
    })
}

/// One schedule as `list --json` gives it: a stable shape, whatever else the app's answer holds.
pub fn row_json<Tz: TimeZone>(schedule: &Value, tz: &Tz, zone: Option<&str>) -> Value
where
    Tz::Offset: std::fmt::Display,
{
    let label = zone_label(zone, tz);
    let next = schedule["nextRunAt"].as_i64();
    json!({
        "id": schedule["id"],
        "title": schedule["title"],
        "project": schedule["project"],
        "enabled": schedule["enabled"],
        "agent": schedule["agent"],
        "model": schedule["model"],
        "permissionMode": schedule["permissionMode"],
        "when": schedule["when"],
        "whenText": when_of(schedule).map(|when| when_text(&when, &label)),
        "nextRunAt": next,
        "nextRunLocal": next.map(|at| at_text(at, tz, zone)),
        "maxRunsPerDay": schedule["maxRunsPerDay"],
        "createdBy": schedule["createdBy"],
        "lastRun": schedule["runs"].get(0).map(|run| run_json(run, tz, zone)),
    })
}

/// What a run started with: "time", "webhook" or "run now".
pub fn trigger_text(trigger: &Value) -> &str {
    match trigger.as_str() {
        Some("now") => "run now",
        Some(other) => other,
        None => "",
    }
}
