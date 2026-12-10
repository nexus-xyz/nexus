//! The person's calendar, read through the Gateway's `google-calendar` connector, as far as a capture needs it: the
//! event that starts now, its series, and the meeting a capture creates for it. Plain rules, no network.
//!
//! The connector answers `{ events: [..] }`, each recurring event as its instances. An instance's id is the series'
//! id, `_`, and its start (`abc_20261210T150000Z`, or `abc_20261210` all day). That prefix is the series key until the
//! connector sends `recurring_event_id`, which then wins.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

use nexus_client::meetings::{CalendarEvent, CreateMeeting, MAX_ATTENDEES, MAX_TITLE_CHARS, NewAttendee, Source};

/// The connector's name on the Gateway.
pub const CONNECTOR: &str = "google-calendar";
/// The offer shows from this long before an event's start…
pub const EARLY: Duration = Duration::minutes(1);
/// …until this long after it.
pub const LATE: Duration = Duration::minutes(5);
/// The title of a meeting with none.
pub const UNTITLED: &str = "Meeting";

/// One event, as the connector answers it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub start: Option<When>,
    #[serde(default)]
    pub end: Option<When>,
    /// The organizer's email.
    #[serde(default)]
    pub organizer: Option<String>,
    #[serde(default)]
    pub attendees: Vec<Invitee>,
    #[serde(default)]
    pub hangout_link: Option<String>,
    #[serde(default)]
    pub recurring_event_id: Option<String>,
}

/// When an event starts or ends: a time with its offset, or a date for an all-day event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct When {
    #[serde(default)]
    pub date_time: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Invitee {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub response_status: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    events: Vec<Value>,
}

/// The body that asks for the events around `now`.
pub fn request(now: DateTime<Utc>) -> Value {
    json!({
        "time_min": (now - LATE - Duration::minutes(1)).to_rfc3339(),
        "time_max": (now + EARLY + Duration::minutes(1)).to_rfc3339(),
        "max_results": 50,
    })
}

/// The events in the connector's answer. An answer of another shape, or an event that does not read, is left out.
pub fn read(answer: &Value) -> Vec<Item> {
    let Ok(page) = serde_json::from_value::<Page>(answer.clone()) else {
        return Vec::new();
    };
    page.events
        .into_iter()
        .filter_map(|event| serde_json::from_value(event).ok())
        .collect()
}

fn instant(when: Option<&When>) -> Option<DateTime<Utc>> {
    let text = when?.date_time.as_deref()?;
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

/// Whether `suffix` is the start a recurring instance's id ends with.
fn instance_start(suffix: &str) -> bool {
    let (date, time) = suffix.split_once('T').unwrap_or((suffix, ""));
    let digits = |text: &str, len: usize| text.len() == len && text.bytes().all(|byte| byte.is_ascii_digit());
    digits(date, 8) && (time.is_empty() || time.strip_suffix('Z').is_some_and(|time| digits(time, 6)))
}

impl Item {
    pub fn starts(&self) -> Option<DateTime<Utc>> {
        instant(self.start.as_ref())
    }

    pub fn ends(&self) -> Option<DateTime<Utc>> {
        instant(self.end.as_ref())
    }

    /// The title a meeting gets: the event's, cut to the Gateway's limit.
    pub fn title(&self) -> String {
        title(self.summary.as_deref().unwrap_or(""))
    }

    /// What every meeting of this event's series shares, or none for a single event.
    pub fn series_key(&self) -> Option<String> {
        if let Some(series) = self.recurring_event_id.as_deref().filter(|id| !id.is_empty()) {
            return Some(series.into());
        }
        let (series, suffix) = self.id.rsplit_once('_')?;
        (!series.is_empty() && instance_start(suffix)).then(|| series.into())
    }

    fn declined_by(&self, email: &str) -> bool {
        self.attendees.iter().any(|invitee| {
            invitee
                .email
                .as_deref()
                .is_some_and(|address| address.eq_ignore_ascii_case(email))
                && invitee.response_status.as_deref() == Some("declined")
        })
    }

    /// The invitees' emails.
    pub fn emails(&self) -> impl Iterator<Item = &str> {
        self.attendees.iter().filter_map(|invitee| invitee.email.as_deref())
    }

    /// The meeting a capture of this event creates.
    pub fn create(&self) -> CreateMeeting {
        let organizer = self.organizer.as_deref();
        let attendees = self
            .emails()
            .take(MAX_ATTENDEES)
            .map(|email| NewAttendee {
                email: email.into(),
                name: None,
                organizer: organizer.map(|organizer| organizer.eq_ignore_ascii_case(email)),
            })
            .collect();
        CreateMeeting {
            title: self.title(),
            source: Source::Desktop,
            calendar: Some(CalendarEvent {
                connector: CONNECTOR.into(),
                event_id: self.id.clone(),
                series_key: self.series_key(),
                starts_at: self.starts().map(|time| time.to_rfc3339()),
                ends_at: self.ends().map(|time| time.to_rfc3339()),
                meeting_url: self.hangout_link.clone(),
            }),
            attendees,
            started_at: None,
        }
    }
}

/// A title cut to the Gateway's limit; an empty one is [`UNTITLED`].
pub fn title(text: &str) -> String {
    match text.trim() {
        "" => UNTITLED.into(),
        text => text.chars().take(MAX_TITLE_CHARS).collect(),
    }
}

/// The meeting a capture with only a title creates.
pub fn untitled_create(text: &str) -> CreateMeeting {
    CreateMeeting {
        title: title(text),
        source: Source::Desktop,
        calendar: None,
        attendees: Vec::new(),
        started_at: None,
    }
}

/// The event to offer now: a timed event that starts within [`EARLY`] before or [`LATE`] after `now`, not cancelled,
/// not declined by `own_email`, and not offered yet (`offered` holds event ids). The first by start.
pub fn starting_now<'a>(
    events: &'a [Item],
    now: DateTime<Utc>,
    own_email: Option<&str>,
    offered: &HashSet<String>,
) -> Option<&'a Item> {
    events
        .iter()
        .filter(|event| event.status.as_deref() != Some("cancelled"))
        .filter(|event| !offered.contains(&event.id))
        .filter(|event| own_email.is_none_or(|email| !event.declined_by(email)))
        .filter_map(|event| event.starts().map(|start| (start, event)))
        .filter(|(start, _)| *start - EARLY <= now && now <= *start + LATE)
        .min_by_key(|(start, _)| *start)
        .map(|(_, event)| event)
}

/// The current event, for a capture started by hand: the one under way now, the latest started.
pub fn under_way(events: &[Item], now: DateTime<Utc>) -> Option<&Item> {
    events
        .iter()
        .filter(|event| event.status.as_deref() != Some("cancelled"))
        .filter_map(|event| Some((event.starts()?, event.ends()?, event)))
        .filter(|(start, end, _)| *start - EARLY <= now && now < *end)
        .max_by_key(|(start, _, _)| *start)
        .map(|(_, _, event)| event)
}

/// Whether any invitee's address is outside `own_email`'s domain.
pub fn has_outsiders<'a>(emails: impl IntoIterator<Item = &'a str>, own_email: &str) -> bool {
    let Some((_, own)) = own_email.rsplit_once('@') else {
        return false;
    };
    emails.into_iter().any(|email| {
        email
            .rsplit_once('@')
            .is_some_and(|(_, domain)| !domain.eq_ignore_ascii_case(own))
    })
}

/// The calendar notice's question.
pub fn offer_text(title: &str) -> String {
    format!("Take notes for {title}?")
}

#[cfg(test)]
#[path = "calendar_tests.rs"]
mod tests;
