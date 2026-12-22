//! A chat as Desktop's sidebar and the browser app's list it: its title as shown and its last activity as a day and a
//! time, read from one entry of [`super::RECENT`]'s `sessions`.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    /// Days since 1970-01-01 (UTC) of its last activity, for the sidebar's groups.
    pub day: Option<i64>,
    /// Its last activity in milliseconds since 1970, for the row's age.
    pub at_ms: Option<i64>,
}

impl SessionSummary {
    /// One entry of `GET /v1/chat/sessions`'s `sessions`.
    pub fn from_json(session: &Value) -> Option<SessionSummary> {
        let id = text(session, "id").filter(|id| !id.is_empty())?;
        let title = text(session, "title")
            .map(|title| title.trim().to_string())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| "Untitled".into());
        let updated = text(session, "updatedAt");
        let day = updated.as_deref().and_then(epoch_day);
        let at_ms = updated.as_deref().and_then(epoch_ms);
        Some(SessionSummary { id, title, day, at_ms })
    }
}

/// The day of an RFC 3339 time (`2026-11-05T14:03:00Z`), in days since 1970-01-01. The date is read as UTC: a session
/// near midnight may land in the next or previous group, which is fine for a list's headings.
pub fn epoch_day(at: &str) -> Option<i64> {
    let date = at.get(..10)?;
    let mut parts = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

/// An RFC 3339 time in milliseconds since 1970, read as UTC to the second (`2026-11-05T14:03:00Z`).
pub fn epoch_ms(at: &str) -> Option<i64> {
    let day = epoch_day(at)?;
    let clock = at.get(11..19).unwrap_or("00:00:00");
    let mut parts = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hours, minutes, seconds) = (parts.next()??, parts.next()??, parts.next()??);
    Some(((day * 86_400) + hours * 3_600 + minutes * 60 + seconds) * 1_000)
}

fn text(value: &Value, field: &str) -> Option<String> {
    value.get(field).and_then(Value::as_str).map(String::from)
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
