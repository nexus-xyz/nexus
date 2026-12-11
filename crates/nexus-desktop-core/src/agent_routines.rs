//! The Assistant's routines for a native shell: the agent API's `/agent/routines` routes read strictly, as the kit's
//! `agent-routines.ts`, and the words the sidebar and the routine's view say. Nexus GPUI draws them
//! (`workspace/assistant_conversations.rs` and `pages/assistant_views/routines.rs`).
//!
//! - A routine is a prompt the Assistant runs on a schedule. Each run is done (with the Assistant's answer), nothing
//!   new, or failed (with why).
//! - The sidebar has one row per routine: "↻ My PRs · 9:00 tomorrow", "Paused" when paused, and "Last run failed" when
//!   its last run failed ([`row_state`]).
//! - The API answers 503 `routines_off` while it keeps none, and an older API 404: both read as [`Read::Off`], and the
//!   sidebar shows no routines.

use std::time::Duration;

use chrono::{DateTime, Datelike as _, Local, TimeZone, Utc};
use serde_json::Value;

pub const ROUTINES_PATH: &str = "/agent/routines";
/// The longest text a run keeps.
const RUN_TEXT_MAX: usize = 4_000;
/// The shortest and the longest interval, in seconds: 10 minutes and 7 days.
const EVERY_MIN: u64 = 600;
const EVERY_MAX: u64 = 7 * 86_400;
/// The words of a failed last run, on its row.
pub const LAST_RUN_FAILED: &str = "Last run failed";

/// `/agent/routines/{id}` for a routine id (`r` and its number, 1 to 9999), None for any other id.
pub fn routine_path(id: &str) -> Option<String> {
    let digits = id.strip_prefix('r')?;
    let valid =
        (1..=4).contains(&digits.len()) && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| format!("{ROUTINES_PATH}/{id}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Day {
    pub const ALL: [Day; 7] = [Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri, Day::Sat, Day::Sun];

    pub fn word(self) -> &'static str {
        match self {
            Day::Mon => "mon",
            Day::Tue => "tue",
            Day::Wed => "wed",
            Day::Thu => "thu",
            Day::Fri => "fri",
            Day::Sat => "sat",
            Day::Sun => "sun",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Day::Mon => "Mon",
            Day::Tue => "Tue",
            Day::Wed => "Wed",
            Day::Thu => "Thu",
            Day::Fri => "Fri",
            Day::Sat => "Sat",
            Day::Sun => "Sun",
        }
    }
}

/// When a routine runs: a time of day ("HH:MM", 24-hour) on some days (every day with None), or an interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    At {
        at: String,
        days: Option<Vec<Day>>,
        timezone: String,
    },
    Every {
        seconds: u64,
        timezone: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Nothing,
    Failed,
}

/// One run of a routine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub at: String,
    pub outcome: Outcome,
    /// The Assistant's answer for a done run, in Markdown.
    pub text: Option<String>,
    /// Why it failed, in one line for people.
    pub error: Option<String>,
    /// The trial run right after Keep.
    pub dry: bool,
    /// The writes it proposed, each waiting on an approval card.
    pub asks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routine {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub schedule: Schedule,
    /// When it runs next (ISO 8601); None when paused or unknown.
    pub next_run_at: Option<String>,
    pub paused: bool,
    pub since: String,
    pub said: String,
    pub last_run: Option<Run>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub routine: Routine,
    /// Newest first.
    pub runs: Vec<Run>,
}

fn iso(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    DateTime::parse_from_rfc3339(text).ok()?;
    Some(text.to_string())
}

fn text(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?;
    (!text.trim().is_empty() && text.len() <= max).then(|| text.to_string())
}

/// An optional field: absent is None, present must read.
fn optional<T>(value: Option<&Value>, read: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    match value {
        None => Some(None),
        Some(value) => read(value).map(Some),
    }
}

fn timezone_of(value: &Value) -> Option<String> {
    let zone = value.as_str()?;
    let valid = (1..=64).contains(&zone.len())
        && zone
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-' | b'/'));
    valid.then(|| zone.to_string())
}

fn time_of_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 5
        && bytes[2] == b':'
        && text[..2].parse::<u8>().is_ok_and(|hour| hour < 24)
        && text[3..].parse::<u8>().is_ok_and(|minute| minute < 60)
        && bytes.iter().enumerate().all(|(at, b)| at == 2 || b.is_ascii_digit())
}

/// A schedule, read strictly: a time of day on known days, each once, or an interval of 10 minutes to 7 days.
pub fn schedule_of(value: &Value) -> Option<Schedule> {
    let timezone = timezone_of(value.get("timezone")?)?;
    if let Some(every) = value.get("everySeconds") {
        let seconds = every.as_u64()?;
        if value.get("at").is_some() || !(EVERY_MIN..=EVERY_MAX).contains(&seconds) {
            return None;
        }
        return Some(Schedule::Every { seconds, timezone });
    }
    let at = value.get("at")?.as_str()?;
    if !time_of_day(at) {
        return None;
    }
    let days = match value.get("days") {
        None => None,
        Some(days) => {
            let list = days.as_array()?;
            let known: Vec<Day> = Day::ALL
                .into_iter()
                .filter(|day| list.iter().any(|each| each.as_str() == Some(day.word())))
                .collect();
            if list.is_empty() || known.len() != list.len() {
                return None;
            }
            Some(known)
        }
    };
    Some(Schedule::At {
        at: at.into(),
        days,
        timezone,
    })
}

/// One run, read strictly.
pub fn run_of(value: &Value) -> Option<Run> {
    let outcome = match value.get("outcome")?.as_str()? {
        "done" => Outcome::Done,
        "nothing" => Outcome::Nothing,
        "failed" => Outcome::Failed,
        _ => return None,
    };
    let dry = match value.get("dry") {
        None => false,
        Some(Value::Bool(true)) => true,
        Some(_) => return None,
    };
    Some(Run {
        at: iso(value.get("at")?)?,
        outcome,
        text: optional(value.get("text"), |text_value| text(text_value, RUN_TEXT_MAX))?,
        error: optional(value.get("error"), |error| text(error, 1_000))?,
        dry,
        asks: optional(value.get("asks"), Value::as_u64)?.unwrap_or(0),
    })
}

/// A routine, read strictly.
pub fn routine_of(value: &Value) -> Option<Routine> {
    let id = value.get("id")?.as_str()?;
    routine_path(id)?;
    let next_run_at = match value.get("nextRunAt")? {
        Value::Null => None,
        at => Some(iso(at)?),
    };
    let last_run = match value.get("lastRun")? {
        Value::Null => None,
        run => Some(run_of(run)?),
    };
    Some(Routine {
        id: id.into(),
        title: text(value.get("title")?, 200)?.trim().to_string(),
        prompt: text(value.get("prompt")?, 8_000)?,
        schedule: schedule_of(value.get("schedule")?)?,
        next_run_at,
        paused: value.get("paused")?.as_bool()?,
        since: iso(value.get("since")?)?,
        said: text(value.get("said")?, 8_000)?,
        last_run,
    })
}

/// How a call ended. `Off`: the API keeps no routines.
#[derive(Debug, Clone, PartialEq)]
pub enum Read<T> {
    Ok(T),
    Off,
    Failed { status: u16, error: Option<String> },
}

/// `list`: a 404 `not_found` is an older API without the route too. For one routine, it means no such routine.
fn read_with<T>(status: u16, body: Option<&Value>, list: bool, read: impl FnOnce(&Value) -> Option<T>) -> Read<T> {
    let error = body.and_then(|body| body.get("error")).and_then(Value::as_str);
    let older = status == 404 && (error.is_none() || (list && error == Some("not_found")));
    if older || (status == 503 && error == Some("routines_off")) {
        return Read::Off;
    }
    if !(200..300).contains(&status) {
        return Read::Failed {
            status,
            error: error.map(String::from),
        };
    }
    match body.and_then(read) {
        Some(value) => Read::Ok(value),
        None => Read::Failed {
            status: 502,
            error: None,
        },
    }
}

/// `GET /agent/routines`: the routines in the order they were kept (one that does not read is left out), and the most
/// a person keeps.
pub fn list_read(status: u16, body: Option<&Value>) -> Read<(Vec<Routine>, u64)> {
    read_with(status, body, true, |body| {
        let max = body.get("max")?.as_u64()?;
        Some((
            body.get("routines")?
                .as_array()?
                .iter()
                .filter_map(routine_of)
                .collect(),
            max,
        ))
    })
}

/// `GET /agent/routines/{id}`: the routine and its runs, newest first (a run that does not read is left out). A
/// routine that is not the person's (404 `not_found`) is a failure.
pub fn detail_read(status: u16, body: Option<&Value>) -> Read<Detail> {
    read_with(status, body, false, |body| {
        let routine = routine_of(body.get("routine")?)?;
        let mut runs: Vec<Run> = body.get("runs")?.as_array()?.iter().filter_map(run_of).collect();
        runs.sort_by_key(|run| std::cmp::Reverse(instant(&run.at)));
        Some(Detail { routine, runs })
    })
}

fn instant(at: &str) -> i64 {
    DateTime::parse_from_rfc3339(at)
        .map(|at| at.timestamp_millis())
        .unwrap_or(0)
}

// The words.

/// When a routine runs next, short, on `now`'s clock: "9:00 today", "9:00 tomorrow", "9:00 Wed" within the week, else
/// "9:00 Dec 9". "Soon" once the time has passed and the API has not moved it yet.
pub fn next_run_label<Tz: TimeZone>(at: &str, now: &DateTime<Tz>) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let at = DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&now.timezone());
    if at <= *now {
        return Some("Soon".into());
    }
    let time = at.format("%-H:%M");
    let days = (at.date_naive() - now.date_naive()).num_days();
    Some(match days {
        0 => format!("{time} today"),
        1 => format!("{time} tomorrow"),
        2..=6 => format!(
            "{time} {}",
            Day::ALL[at.weekday().num_days_from_monday() as usize].label()
        ),
        _ => format!("{time} {}", at.format("%b %-d")),
    })
}

/// A routine's row in the Assistant's conversation list: its title, what ends it, and whether the last run failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowState {
    pub title: String,
    /// "Last run failed" wins, because it needs the person; then "Paused"; then the next run. None without any.
    pub trail: Option<String>,
    pub failed: bool,
    /// The whole row in words, for a screen reader: "↻ My PRs · 9:00 tomorrow · Last run failed".
    pub line: String,
}

/// The row of `routine` at `now`.
pub fn row_state<Tz: TimeZone>(routine: &Routine, now: &DateTime<Tz>) -> RowState
where
    Tz::Offset: std::fmt::Display,
{
    let failed = routine
        .last_run
        .as_ref()
        .is_some_and(|run| run.outcome == Outcome::Failed);
    let when = if routine.paused {
        Some("Paused".to_string())
    } else {
        routine.next_run_at.as_deref().and_then(|at| next_run_label(at, now))
    };
    let mut line = format!("↻ {}", routine.title);
    for part in when.iter().map(String::as_str).chain(failed.then_some(LAST_RUN_FAILED)) {
        line.push_str(" · ");
        line.push_str(part);
    }
    RowState {
        title: routine.title.clone(),
        trail: if failed { Some(LAST_RUN_FAILED.into()) } else { when },
        failed,
        line,
    }
}

/// The rows on this computer's clock now.
pub fn rows(routines: &[Routine]) -> Vec<RowState> {
    let now = Local::now();
    routines.iter().map(|routine| row_state(routine, &now)).collect()
}

/// The routine rows the conversation list shows at `now`, each with its routine's id: those whose title holds
/// `query`, ignoring case. An empty query keeps them all.
pub fn list_rows<Tz: TimeZone>(routines: &[Routine], query: &str, now: &DateTime<Tz>) -> Vec<(String, RowState)>
where
    Tz::Offset: std::fmt::Display,
{
    let query = query.trim().to_lowercase();
    routines
        .iter()
        .filter(|routine| query.is_empty() || routine.title.to_lowercase().contains(&query))
        .map(|routine| (routine.id.clone(), row_state(routine, now)))
        .collect()
}

/// What a run says: its answer, "Nothing new", or why it failed.
pub fn run_text(run: &Run) -> String {
    match run.outcome {
        Outcome::Done => run.text.clone().unwrap_or_else(|| "Done".into()),
        Outcome::Nothing => "Nothing new".into(),
        Outcome::Failed => run.error.clone().unwrap_or_else(|| "It failed.".into()),
    }
}

/// The line over a run: when it ran on this computer's clock, then "Trial run" and the writes waiting for the person.
pub fn run_meta<Tz: TimeZone>(run: &Run, zone: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let mut meta = DateTime::parse_from_rfc3339(&run.at)
        .map(|at| at.with_timezone(zone).format("%b %-d · %-H:%M").to_string())
        .unwrap_or_default();
    if run.outcome == Outcome::Failed {
        meta.push_str(" · Failed");
    }
    if run.dry {
        meta.push_str(" · Trial run");
    }
    match run.asks {
        0 => {}
        1 => meta.push_str(" · 1 write waits for you"),
        asks => meta.push_str(&format!(" · {asks} writes wait for you")),
    }
    meta
}

/// When it runs, in words: "Every day at 9:00", "Weekdays at 9:00", "Mon, Wed at 9:00", "Every 2 hours".
pub fn schedule_text(schedule: &Schedule) -> String {
    match schedule {
        Schedule::At { at, days, timezone } => {
            let at = at.strip_prefix('0').unwrap_or(at);
            let when = match days.as_deref() {
                None => "Every day".to_string(),
                Some(days) if days.len() == 7 => "Every day".to_string(),
                Some([Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri]) => "Weekdays".to_string(),
                Some([Day::Sat, Day::Sun]) => "Weekends".to_string(),
                Some(days) => days.iter().map(|day| day.label()).collect::<Vec<_>>().join(", "),
            };
            format!("{when} at {at} ({timezone})")
        }
        Schedule::Every { seconds, .. } => {
            let (count, unit) = if seconds % 86_400 == 0 {
                (seconds / 86_400, "day")
            } else if seconds % 3_600 == 0 {
                (seconds / 3_600, "hour")
            } else {
                (seconds.div_ceil(60), "minute")
            };
            if count == 1 {
                format!("Every {unit}")
            } else {
                format!("Every {count} {unit}s")
            }
        }
    }
}

/// When the sidebar reads the routines again: a minute after the soonest next run, so the row shows its result and the
/// run after it. At least a minute, at most six hours; None while no routine runs.
pub fn refresh_after(routines: &[Routine], now: DateTime<Utc>) -> Option<Duration> {
    let soonest = routines
        .iter()
        .filter(|routine| !routine.paused)
        .filter_map(|routine| routine.next_run_at.as_deref())
        .filter_map(|at| DateTime::parse_from_rfc3339(at).ok())
        .map(|at| (at.with_timezone(&Utc) - now).num_seconds())
        .min()?;
    Some(Duration::from_secs((soonest + 60).clamp(60, 6 * 3_600) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn routine() -> Value {
        json!({
            "id": "r1", "title": "My PRs", "prompt": "Summarize what my PRs need",
            "schedule": { "at": "09:00", "timezone": "Europe/Madrid" },
            "nextRunAt": "2026-12-01T08:00:00.000Z", "paused": false, "since": "2026-11-29T18:00:00.000Z",
            "said": "every morning, summarize what my PRs need",
            "lastRun": { "at": "2026-11-30T08:00:05.000Z", "outcome": "done", "text": "Two PRs need you." }
        })
    }

    /// 2026-11-30 (a Monday) at 10:00 in UTC+1.
    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-11-30T10:00:00+01:00").expect("a time")
    }

    #[test]
    fn reads_a_routine_strictly() {
        let read = routine_of(&routine()).expect("a routine");
        assert_eq!(read.title, "My PRs");
        assert_eq!(
            read.schedule,
            Schedule::At {
                at: "09:00".into(),
                days: None,
                timezone: "Europe/Madrid".into()
            }
        );
        assert_eq!(read.last_run.expect("a run").outcome, Outcome::Done);
        for (field, bad) in [
            ("id", json!("w1")),
            ("id", json!("r0")),
            ("title", json!(" ")),
            ("nextRunAt", json!("tomorrow")),
            ("paused", json!("no")),
            ("since", json!(1)),
            ("lastRun", json!({ "at": "2026-11-30T08:00:05Z", "outcome": "skipped" })),
            ("schedule", json!({ "at": "9:00", "timezone": "UTC" })),
            ("schedule", json!({ "at": "24:00", "timezone": "UTC" })),
            ("schedule", json!({ "at": "09:00", "days": [], "timezone": "UTC" })),
            (
                "schedule",
                json!({ "at": "09:00", "days": ["mon", "mon"], "timezone": "UTC" }),
            ),
            ("schedule", json!({ "at": "09:00" })),
            ("schedule", json!({ "everySeconds": 599, "timezone": "UTC" })),
            (
                "schedule",
                json!({ "everySeconds": 3600, "at": "09:00", "timezone": "UTC" }),
            ),
        ] {
            let mut value = routine();
            value[field] = bad;
            assert!(routine_of(&value).is_none(), "{field}");
        }
        for field in ["nextRunAt", "lastRun"] {
            let mut value = routine();
            value.as_object_mut().expect("an object").remove(field);
            assert!(routine_of(&value).is_none(), "{field} is required");
        }
        let mut paused = routine();
        paused["nextRunAt"] = Value::Null;
        paused["lastRun"] = Value::Null;
        paused["schedule"] = json!({ "at": "09:00", "days": ["fri", "mon"], "timezone": "UTC" });
        let paused = routine_of(&paused).expect("a routine");
        assert_eq!((paused.next_run_at, paused.last_run), (None, None));
        assert!(matches!(paused.schedule, Schedule::At { days: Some(days), .. } if days == [Day::Mon, Day::Fri]));
    }

    #[test]
    fn list_rows_keep_the_ids_and_narrow_by_title() {
        let mut second = routine();
        second["id"] = json!("r2");
        second["title"] = json!("Inbox digest");
        let routines = [routine(), second].map(|value| routine_of(&value).expect("a routine"));
        let ids = |query: &str| -> Vec<String> {
            list_rows(&routines, query, &now())
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        };
        assert_eq!(ids(""), ["r1", "r2"]);
        assert_eq!(ids("  INBOX "), ["r2"]);
        assert!(ids("lisbon").is_empty());
        let (_, row) = &list_rows(&routines, "", &now())[0];
        assert_eq!(row, &row_state(&routines[0], &now()));
    }

    #[test]
    fn reads_runs_strictly() {
        let run = run_of(&json!({ "at": "2026-11-30T08:00:05Z", "outcome": "failed", "error": "GitHub did not answer", "dry": true, "asks": 2 })).expect("a run");
        assert_eq!((run.outcome, run.dry, run.asks), (Outcome::Failed, true, 2));
        for bad in [
            json!({ "at": "soon", "outcome": "done" }),
            json!({ "at": "2026-11-30T08:00:05Z", "outcome": "done", "text": "x".repeat(4_001) }),
            json!({ "at": "2026-11-30T08:00:05Z", "outcome": "done", "dry": false }),
            json!({ "at": "2026-11-30T08:00:05Z", "outcome": "done", "asks": -1 }),
            json!({ "at": "2026-11-30T08:00:05Z", "outcome": "done", "text": 7 }),
        ] {
            assert!(run_of(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn off_for_routines_off_and_an_older_api_and_a_failure_otherwise() {
        let list = json!({ "routines": [routine(), { "id": "bad" }], "max": 10 });
        assert_eq!(
            list_read(200, Some(&list)),
            Read::Ok((vec![routine_of(&routine()).expect("a routine")], 10))
        );
        assert_eq!(list_read(404, None), Read::Off);
        assert_eq!(list_read(404, Some(&json!({ "error": "not_found" }))), Read::Off);
        assert_eq!(list_read(503, Some(&json!({ "error": "routines_off" }))), Read::Off);
        assert_eq!(
            list_read(503, Some(&json!({ "error": "routines_unavailable" }))),
            Read::Failed {
                status: 503,
                error: Some("routines_unavailable".into())
            }
        );
        assert_eq!(
            list_read(200, Some(&json!({ "routines": [] }))),
            Read::Failed {
                status: 502,
                error: None
            }
        );
        assert_eq!(
            detail_read(404, Some(&json!({ "error": "not_found" }))),
            Read::Failed {
                status: 404,
                error: Some("not_found".into())
            }
        );
    }

    #[test]
    fn the_detail_lists_its_runs_newest_first() {
        let body = json!({ "routine": routine(), "runs": [
            { "at": "2026-11-28T08:00:00Z", "outcome": "nothing" },
            { "at": "2026-11-30T08:00:00Z", "outcome": "done", "text": "Two PRs" },
            { "outcome": "done" },
            { "at": "2026-11-29T08:00:00Z", "outcome": "failed", "error": "GitHub did not answer" },
        ] });
        let Read::Ok(detail) = detail_read(200, Some(&body)) else {
            panic!("a detail")
        };
        assert_eq!(
            detail.runs.iter().map(run_text).collect::<Vec<_>>(),
            ["Two PRs", "GitHub did not answer", "Nothing new"]
        );
    }

    #[test]
    fn the_next_run_says_when_on_this_clock() {
        let now = now();
        let label = |at: &str| next_run_label(at, &now).expect("a label");
        assert_eq!(label("2026-11-30T16:30:00+01:00"), "16:30 today");
        assert_eq!(label("2026-12-01T08:00:00Z"), "9:00 tomorrow");
        assert_eq!(label("2026-12-02T08:00:00Z"), "9:00 Wed");
        assert_eq!(label("2026-12-06T08:00:00Z"), "9:00 Sun");
        assert_eq!(label("2026-12-07T08:00:00Z"), "9:00 Dec 7");
        assert_eq!(label("2026-11-30T08:00:00Z"), "Soon");
        assert_eq!(next_run_label("tomorrow", &now), None);
    }

    #[test]
    fn a_row_says_its_next_run_paused_or_a_failed_last_run() {
        let now = now();
        let mut read = routine_of(&routine()).expect("a routine");
        assert_eq!(
            row_state(&read, &now),
            RowState {
                title: "My PRs".into(),
                trail: Some("9:00 tomorrow".into()),
                failed: false,
                line: "↻ My PRs · 9:00 tomorrow".into(),
            }
        );
        read.paused = true;
        read.next_run_at = None;
        assert_eq!(row_state(&read, &now).trail.as_deref(), Some("Paused"));
        read.last_run.as_mut().expect("a run").outcome = Outcome::Failed;
        let failed = row_state(&read, &now);
        assert!(failed.failed);
        assert_eq!(failed.trail.as_deref(), Some(LAST_RUN_FAILED));
        assert_eq!(failed.line, "↻ My PRs · Paused · Last run failed");
        read.paused = false;
        assert_eq!(row_state(&read, &now).line, "↻ My PRs · Last run failed");
    }

    #[test]
    fn says_the_schedule_and_each_run() {
        let at = |days: Option<Vec<Day>>| Schedule::At {
            at: "09:00".into(),
            days,
            timezone: "UTC".into(),
        };
        assert_eq!(schedule_text(&at(None)), "Every day at 9:00 (UTC)");
        assert_eq!(
            schedule_text(&at(Some(vec![Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri]))),
            "Weekdays at 9:00 (UTC)"
        );
        assert_eq!(
            schedule_text(&at(Some(vec![Day::Mon, Day::Wed]))),
            "Mon, Wed at 9:00 (UTC)"
        );
        let every = |seconds| Schedule::Every {
            seconds,
            timezone: "UTC".into(),
        };
        assert_eq!(schedule_text(&every(3_600)), "Every hour");
        assert_eq!(schedule_text(&every(7_200)), "Every 2 hours");
        assert_eq!(schedule_text(&every(1_800)), "Every 30 minutes");
        assert_eq!(schedule_text(&every(86_400 * 2)), "Every 2 days");
        let zone = FixedOffset::east_opt(3_600).expect("a zone");
        let run =
            run_of(&json!({ "at": "2026-11-30T08:00:05Z", "outcome": "done", "dry": true, "asks": 2 })).expect("a run");
        assert_eq!(
            run_meta(&run, &zone),
            "Nov 30 · 9:00 · Trial run · 2 writes wait for you"
        );
        assert_eq!(run_text(&run), "Done");
    }

    #[test]
    fn reads_again_a_minute_after_the_soonest_run() {
        let now = now().with_timezone(&Utc);
        let mut first = routine_of(&routine()).expect("a routine");
        let mut second = first.clone();
        second.next_run_at = Some("2026-11-30T10:00:00Z".into());
        assert_eq!(
            refresh_after(&[first.clone(), second.clone()], now),
            Some(Duration::from_secs(3_600 + 60))
        );
        second.paused = true;
        assert_eq!(
            refresh_after(&[first.clone(), second], now),
            Some(Duration::from_secs(6 * 3_600))
        );
        first.next_run_at = Some("2026-11-30T08:00:00Z".into());
        assert_eq!(refresh_after(&[first.clone()], now), Some(Duration::from_secs(60)));
        first.next_run_at = None;
        assert_eq!(refresh_after(&[first], now), None);
    }

    #[test]
    fn a_path_only_for_a_routine_id() {
        assert_eq!(routine_path("r12").as_deref(), Some("/agent/routines/r12"));
        assert_eq!(
            (routine_path("r0"), routine_path("r12345"), routine_path("../r1")),
            (None, None, None)
        );
    }
}
