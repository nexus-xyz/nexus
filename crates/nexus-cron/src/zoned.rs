//! A cron line's runs in an IANA time zone, from jiff's time zone database (bundled, so every platform reads the same
//! rules), so a schedule keeps its own zone whatever zone the computer is in.
//!
//! Daylight saving changes move a wall clock in two ways:
//!
//! - When clocks spring forward, a time in the gap does not exist (02:30 when 02:00 jumps to 03:00). Its run happens
//!   once, at the first minute after the gap. Several times in one gap make one run.
//! - When clocks fall back, a time in the repeated hour happens twice (01:30 summer time, then 01:30 winter time). Its
//!   run happens once, at the first of the two. Each wall-clock time the line names in that hour runs once, so a line
//!   every 15 minutes runs at 01:00, 01:15, 01:30 and 01:45 summer time, then at 02:00 winter time.

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDateTime, Timelike, Utc};
use jiff::tz::{AmbiguousOffset, TimeZone};

use crate::Cron;

/// The longest gap a zone's clock change makes, in minutes: no zone skips more than a day.
const LONGEST_GAP: i64 = 24 * 60;

/// An IANA time zone, read ([`zone`]).
#[derive(Debug, Clone)]
pub struct Zone {
    name: String,
    tz: TimeZone,
}

impl PartialEq for Zone {
    fn eq(&self, other: &Zone) -> bool {
        self.name == other.name
    }
}

impl Eq for Zone {}

impl Zone {
    /// Its name, as it was read: `Europe/Lisbon`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Instant `at` on this zone's clock, with the zone's offset then.
    pub fn at(&self, at: DateTime<Utc>) -> DateTime<FixedOffset> {
        let offset = jiff::Timestamp::from_second(at.timestamp())
            .map(|stamp| self.tz.to_offset(stamp).seconds())
            .unwrap_or(0);
        let offset = FixedOffset::east_opt(offset).unwrap_or_else(|| FixedOffset::east_opt(0).expect("UTC"));
        at.with_timezone(&offset)
    }

    /// The instant wall-clock time `wall` names here (module docs): the first of two in a repeated hour, the first
    /// minute after the gap for one that does not exist.
    fn instant(&self, wall: NaiveDateTime) -> Option<DateTime<Utc>> {
        for minutes in 0..=LONGEST_GAP {
            let civil = civil(wall + Duration::minutes(minutes))?;
            let ambiguous = self.tz.to_ambiguous_timestamp(civil);
            if matches!(ambiguous.offset(), AmbiguousOffset::Gap { .. }) {
                continue;
            }
            let stamp = ambiguous.earlier().ok()?;
            return DateTime::from_timestamp(stamp.as_second(), 0);
        }
        None
    }
}

fn civil(wall: NaiveDateTime) -> Option<jiff::civil::DateTime> {
    jiff::civil::DateTime::new(
        i16::try_from(wall.year()).ok()?,
        i8::try_from(wall.month()).ok()?,
        i8::try_from(wall.day()).ok()?,
        i8::try_from(wall.hour()).ok()?,
        i8::try_from(wall.minute()).ok()?,
        0,
        0,
    )
    .ok()
}

/// Read an IANA time zone name, such as `Europe/Lisbon` or `UTC`. The error is a line to show.
pub fn zone(name: &str) -> Result<Zone, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name a time zone, such as Europe/Lisbon.".into());
    }
    let tz = TimeZone::get(name)
        .map_err(|_| format!("“{name}” is not a time zone. Use an IANA name, such as Europe/Lisbon or UTC."))?;
    Ok(Zone {
        name: name.to_string(),
        tz,
    })
}

impl Cron {
    /// Its next `count` runs after `after`, in zone `zone`, each once (module docs), on that zone's clock.
    pub fn next_runs_in(&self, zone: &Zone, after: DateTime<Utc>, count: usize) -> Vec<DateTime<FixedOffset>> {
        let mut runs: Vec<DateTime<Utc>> = Vec::new();
        for wall in self.wall_runs_after(zone.at(after).naive_local()) {
            if runs.len() >= count {
                break;
            }
            let Some(at) = zone.instant(wall) else {
                continue;
            };
            if at > after && runs.last().is_none_or(|last| *last < at) {
                runs.push(at);
            }
        }
        runs.into_iter().map(|run| zone.at(run)).collect()
    }
}

#[cfg(test)]
#[path = "zoned_tests.rs"]
mod tests;
