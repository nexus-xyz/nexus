//! A cron line's runs in an IANA time zone, from the time zone database (`chrono-tz`), so a schedule keeps its own
//! zone whatever zone the computer is in.
//!
//! Daylight saving changes move a wall clock in two ways:
//!
//! - When clocks spring forward, a time in the gap does not exist (02:30 when 02:00 jumps to 03:00). Its run happens
//!   once, at the first minute after the gap. Several times in one gap make one run.
//! - When clocks fall back, a time in the repeated hour happens twice (01:30 summer time, then 01:30 winter time). Its
//!   run happens once, at the first of the two.

use chrono::{DateTime, Duration, LocalResult, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::Cron;

/// The longest gap a zone's clock change makes, in minutes: no zone skips more than a day.
const LONGEST_GAP: i64 = 24 * 60;

/// Read an IANA time zone name, such as `Europe/Lisbon` or `UTC`. The error is a line to show.
pub fn zone(name: &str) -> Result<Tz, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name a time zone, such as Europe/Lisbon.".into());
    }
    name.parse::<Tz>()
        .map_err(|_| format!("“{name}” is not a time zone. Use an IANA name, such as Europe/Lisbon or UTC."))
}

/// The instant wall-clock time `wall` names in `tz` (module docs): the first of two in a repeated hour, the first
/// minute after the gap for one that does not exist.
fn instant(tz: Tz, wall: NaiveDateTime) -> Option<DateTime<Tz>> {
    match tz.from_local_datetime(&wall) {
        LocalResult::Single(at) => Some(at),
        LocalResult::Ambiguous(first, _) => Some(first),
        LocalResult::None => (1..=LONGEST_GAP)
            .find_map(|minutes| tz.from_local_datetime(&(wall + Duration::minutes(minutes))).earliest()),
    }
}

impl Cron {
    /// Its next `count` runs after `after`, in time zone `tz`, each once (module docs).
    pub fn next_runs_in(&self, tz: Tz, after: DateTime<Utc>, count: usize) -> Vec<DateTime<Tz>> {
        let mut runs: Vec<DateTime<Tz>> = Vec::new();
        for wall in self.wall_runs_after(after.with_timezone(&tz).naive_local()) {
            if runs.len() >= count {
                break;
            }
            let Some(at) = instant(tz, wall) else {
                continue;
            };
            if at > after && runs.last().is_none_or(|last| *last < at) {
                runs.push(at);
            }
        }
        runs
    }
}

#[cfg(test)]
#[path = "zoned_tests.rs"]
mod tests;
