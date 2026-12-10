use serde_json::json;

use super::*;

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text).expect("a time").with_timezone(&Utc)
}

fn answer() -> Value {
    json!({ "events": [
        {
            "id": "abc_20261210T150000Z", "status": "confirmed", "summary": "Daily",
            "start": { "date_time": "2026-12-10T15:00:00Z" }, "end": { "date_time": "2026-12-10T15:15:00Z" },
            "html_link": "https://calendar.example/e", "organizer": "ana@example.com",
            "attendees": [
                { "email": "ana@example.com", "response_status": "accepted" },
                { "email": "bo@example.com", "response_status": "needsAction" },
                { "email": "guest@example.org", "response_status": "accepted" },
            ],
            "hangout_link": "https://meet.example/abc",
            "recurring_event_id": "abc", "ical_uid": "abc@google.com",
        },
        { "id": "holiday", "summary": "Holiday", "start": { "date": "2026-12-10" }, "end": { "date": "2026-12-11" } },
        "not an event",
        { "id": "late", "summary": "Review", "start": { "date_time": "2026-12-10T16:00:00+01:00" },
          "end": { "date_time": "2026-12-10T16:30:00+01:00" }, "status": "cancelled" },
    ]})
}

#[test]
fn reads_the_connectors_events_and_skips_what_does_not_read() {
    let events = read(&answer());
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].starts(), Some(at("2026-12-10T15:00:00Z")));
    assert_eq!(events[1].starts(), None, "an all-day event has no time");
    assert_eq!(read(&json!("nope")), vec![]);
    assert_eq!(read(&json!({ "events": 3 })), vec![]);
}

#[test]
fn the_request_asks_for_a_window_around_now() {
    let body = request(at("2026-12-10T15:00:00Z"));
    assert_eq!(body["time_min"], "2026-12-10T14:54:00+00:00");
    assert_eq!(body["time_max"], "2026-12-10T15:02:00+00:00");
}

#[test]
fn a_recurring_instance_is_keyed_by_its_series_id_not_its_event_id() {
    // As the connector answers an instance: Google names its series in `recurring_event_id`.
    let google = &read(&json!({ "events": [ {
        "id": "5qv3k0f1_20261211T150000Z", "summary": "Daily",
        "start": { "date_time": "2026-12-11T15:00:00Z" }, "end": { "date_time": "2026-12-11T15:15:00Z" },
        "recurring_event_id": "5qv3k0f1", "ical_uid": "5qv3k0f1@google.com",
    } ] }))[0];
    assert_eq!(google.series_key().as_deref(), Some("5qv3k0f1"));
    assert_eq!(
        google.create().calendar.expect("the event").series_key.as_deref(),
        Some("5qv3k0f1")
    );
    // Outlook names it in `series_master_id`.
    let outlook = &read(&json!({ "events": [ {
        "id": "AAMkAGI2TG93AAA=", "series_master_id": "AAMkAGI2TG92AAA=", "ical_uid": "040000008200E00074C5B7",
    } ] }))[0];
    assert_eq!(outlook.series_key().as_deref(), Some("AAMkAGI2TG92AAA="));
}

#[test]
fn a_one_off_event_is_its_own_series() {
    let one_off = Item {
        id: "evt_once".into(),
        ..Item::default()
    };
    assert_eq!(one_off.series_key().as_deref(), Some("evt_once"));
    // An instance-looking id is not parsed: only the connector's series id makes a series.
    let empty_series = Item {
        id: "abc_20261210T150000Z".into(),
        recurring_event_id: Some(String::new()),
        ..Item::default()
    };
    assert_eq!(empty_series.series_key().as_deref(), Some("abc_20261210T150000Z"));
    assert_eq!(Item::default().series_key(), None);
}

#[test]
fn the_offer_shows_from_a_minute_before_to_five_after_the_start_once() {
    let events = read(&answer());
    let none = HashSet::new();
    let offered = |now: &str| starting_now(&events, at(now), None, &none).map(|event| event.id.as_str());
    assert_eq!(offered("2026-12-10T14:58:59Z"), None);
    assert_eq!(offered("2026-12-10T14:59:00Z"), Some("abc_20261210T150000Z"));
    assert_eq!(offered("2026-12-10T15:05:00Z"), Some("abc_20261210T150000Z"));
    assert_eq!(offered("2026-12-10T15:05:01Z"), None);
    let shown: HashSet<String> = ["abc_20261210T150000Z".to_string()].into();
    assert_eq!(starting_now(&events, at("2026-12-10T15:00:00Z"), None, &shown), None);
}

#[test]
fn a_cancelled_or_declined_event_is_not_offered() {
    let events = read(&answer());
    let none = HashSet::new();
    // The cancelled one starts at 15:00Z too.
    assert_eq!(
        starting_now(&events[2..], at("2026-12-10T15:00:00Z"), None, &none),
        None
    );
    let mut declined = events.clone();
    declined[0].attendees[1].response_status = Some("declined".into());
    assert_eq!(
        starting_now(&declined, at("2026-12-10T15:00:00Z"), Some("BO@example.com"), &none),
        None
    );
}

#[test]
fn a_capture_by_hand_takes_the_event_under_way() {
    let events = read(&answer());
    assert_eq!(
        under_way(&events, at("2026-12-10T15:10:00Z")).map(|event| event.title()),
        Some("Daily".into())
    );
    assert_eq!(under_way(&events, at("2026-12-10T15:15:00Z")), None);
}

#[test]
fn the_meeting_names_the_event_its_series_and_its_attendees() {
    let create = read(&answer())[0].create();
    assert_eq!(create.title, "Daily");
    let calendar = create.calendar.expect("the event");
    assert_eq!(calendar.connector, "google-calendar");
    assert_eq!(calendar.event_id, "abc_20261210T150000Z");
    assert_eq!(calendar.series_key.as_deref(), Some("abc"));
    assert_eq!(calendar.starts_at.as_deref(), Some("2026-12-10T15:00:00+00:00"));
    assert_eq!(calendar.meeting_url.as_deref(), Some("https://meet.example/abc"));
    let organizers: Vec<_> = create.attendees.iter().map(|invitee| invitee.organizer).collect();
    assert_eq!(organizers, [Some(true), Some(false), Some(false)]);
    assert_eq!(create.started_at, None);
}

#[test]
fn a_title_is_cut_and_never_empty() {
    assert_eq!(title("  "), UNTITLED);
    assert_eq!(title(&"x".repeat(250)).len(), MAX_TITLE_CHARS);
    let create = untitled_create(" Design review ");
    assert_eq!((create.title.as_str(), create.calendar), ("Design review", None));
}

#[test]
fn outsiders_are_invitees_of_another_domain() {
    let event = &read(&answer())[0];
    assert!(has_outsiders(event.emails(), "ana@example.com"));
    assert!(!has_outsiders(["bo@EXAMPLE.com"], "ana@example.com"));
    assert!(!has_outsiders(["bo@example.com"], "no address"));
}

#[test]
fn the_offer_asks_by_the_events_title() {
    assert_eq!(offer_text("Daily"), "Take notes for Daily?");
}
