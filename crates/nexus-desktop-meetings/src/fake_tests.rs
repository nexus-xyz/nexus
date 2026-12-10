//! The fake answers as the Gateway does, and the real adapter reads it: statuses, the error envelope and its codes.

use nexus_client::meetings::{CalendarEvent, MAX_TURN_CHARS, MeetingError};

use super::*;
use crate::api::ApiError;
use crate::calendar::untitled_create;

fn last_status(fake: &FakeGateway) -> u16 {
    fake.calls().last().expect("a call").2
}

/// One raw call, as the transport hands it back.
async fn raw(fake: &FakeGateway, method: Method, path: &str, body: Value) -> Result<Value, nexus_client::Error> {
    fake.send(method, path.into(), body).await
}

fn code_of(answer: Result<Value, nexus_client::Error>) -> (u16, Option<String>) {
    match answer {
        Err(nexus_client::Error::Core(core)) => (core.status, core.code),
        other => panic!("expected a Gateway error, got {other:?}"),
    }
}

fn turn(seq: u64, text: &str) -> Turn {
    Turn {
        seq,
        channel: Channel::Mic,
        speaker: "A".into(),
        start_ms: 0,
        end_ms: 10,
        text: text.into(),
    }
}

#[tokio::test]
async fn every_error_has_the_gateways_envelope() {
    let fake = FakeGateway::default();
    let (status, body) = fake.respond(Method::Get, nexus_client::meetings::STATUS, &Value::Null);
    assert_eq!(status, 503);
    assert_eq!(
        body,
        json!({ "error": { "message": "meetings are off", "type": "not_configured", "code": "meetings_disabled" } })
    );
    let (status, body) = invalid("x");
    assert_eq!(
        (status, &body["error"]["type"], &body["error"]["code"]),
        (400, &json!("invalid_request_error"), &json!("meeting_invalid"))
    );
}

#[tokio::test]
async fn status_is_503_with_the_switch_off_and_enabled_false_with_the_policy_off() {
    let fake = FakeGateway::default();
    assert_eq!(
        fake.api().status().await,
        Err(ApiError::Meeting(MeetingError::Disabled))
    );
    assert_eq!(last_status(&fake), 503);
    fake.set_enabled(true);
    assert!(fake.api().status().await.expect("on").enabled);
    fake.set_policy_off(true);
    let status = fake.api().status().await.expect("200 with the policy off");
    assert_eq!((status.enabled, last_status(&fake)), (false, 200));
}

#[tokio::test]
async fn a_new_capture_is_201_and_another_members_is_200_not_created() {
    let fake = FakeGateway::on();
    let created = fake.api().create(untitled_create("Daily")).await.expect("created");
    assert!(created.created && created.meeting.mine);
    assert_eq!(last_status(&fake), 201);
    assert_eq!(
        fake.api().create(untitled_create("Other")).await,
        Err(ApiError::Meeting(MeetingError::CaptureOpen))
    );
    assert_eq!(last_status(&fake), 409);

    let fake = FakeGateway::on();
    fake.captured_by("evt_1", None);
    let mut create = untitled_create("Daily");
    create.calendar = Some(CalendarEvent {
        connector: "google-calendar".into(),
        event_id: "evt_1".into(),
        series_key: Some("evt".into()),
        starts_at: None,
        ends_at: None,
        meeting_url: None,
    });
    let theirs = fake.api().create(create).await.expect("their capture");
    assert_eq!(
        (theirs.created, theirs.meeting.recorder.name, last_status(&fake)),
        (false, None, 200)
    );
}

#[tokio::test]
async fn a_field_the_gateway_does_not_name_is_refused() {
    let fake = FakeGateway::on();
    let path = nexus_client::meetings::MEETINGS;
    let extra = json!({ "title": "Daily", "notes": "x" });
    assert_eq!(
        code_of(raw(&fake, Method::Post, path, extra).await),
        (400, Some("meeting_invalid".into()))
    );
    let attendee = json!({ "title": "Daily", "attendees": [ { "email": "a@example.com", "userId": "usr_a" } ] });
    assert_eq!(
        code_of(raw(&fake, Method::Post, path, attendee).await).1.as_deref(),
        Some("meeting_invalid")
    );
    let not_object = json!(["Daily"]);
    assert_eq!(
        code_of(raw(&fake, Method::Post, path, not_object).await).1.as_deref(),
        Some("invalid_request")
    );
    // What the adapter sends reads.
    assert!(fake.api().create(untitled_create("Daily")).await.is_ok());
}

#[tokio::test]
async fn the_policy_refuses_heartbeats_turns_and_tokens_but_not_the_end() {
    let fake = FakeGateway::on();
    let id = fake
        .api()
        .create(untitled_create("Daily"))
        .await
        .expect("created")
        .meeting
        .id;
    fake.set_policy_off(true);
    let off = Err(ApiError::Meeting(MeetingError::PolicyOff));
    assert_eq!(fake.api().heartbeat(&id).await.map(drop), off);
    assert_eq!(last_status(&fake), 403);
    assert_eq!(fake.api().turns(&id, vec![turn(0, "Hi.")]).await.map(drop), off);
    assert_eq!(fake.api().voice_socket(&id, Channel::Mic).await.map(drop), off);
    assert_eq!(fake.api().create(untitled_create("Next")).await.map(drop), off);
    let ended = fake
        .api()
        .end(&id, StopReason::Stopped)
        .await
        .expect("the end still works");
    assert_eq!(ended.state, MeetingState::Ended);
}

#[tokio::test]
async fn a_body_over_a_million_bytes_is_413() {
    let fake = FakeGateway::on();
    let id = fake
        .api()
        .create(untitled_create("Daily"))
        .await
        .expect("created")
        .meeting
        .id;
    let long = "é".repeat(MAX_TURN_CHARS);
    let turns = (0..200).map(|seq| turn(seq, &long)).collect();
    assert_eq!(fake.api().turns(&id, turns).await.map(drop), Err(ApiError::Status(413)));
    assert_eq!(
        code_of(
            raw(
                &fake,
                Method::Post,
                &nexus_client::meetings::turns(&id),
                json!({ "turns": [] })
            )
            .await
        )
        .0,
        400
    );
}

#[tokio::test]
async fn turns_after_the_end_land_and_later_ones_are_409() {
    let fake = FakeGateway::on();
    let id = fake
        .api()
        .create(untitled_create("Daily"))
        .await
        .expect("created")
        .meeting
        .id;
    fake.api().end(&id, StopReason::Stopped).await.expect("ended");
    let late = fake
        .api()
        .turns(&id, vec![turn(0, "Late.")])
        .await
        .expect("a late flush");
    assert_eq!((late.written, late.state), (1, MeetingState::Ended));
    assert_eq!(
        fake.api().heartbeat(&id).await.map(drop),
        Err(ApiError::Meeting(MeetingError::NotRecording))
    );
    fake.discard(&id);
    assert_eq!(
        fake.api().end(&id, StopReason::Stopped).await.map(drop),
        Err(ApiError::Meeting(MeetingError::NotFound))
    );
}

#[tokio::test]
async fn a_meeting_token_names_its_purpose_channel_and_meeting() {
    let fake = FakeGateway::on();
    let id = fake
        .api()
        .create(untitled_create("Daily"))
        .await
        .expect("created")
        .meeting
        .id;
    assert_eq!(
        fake.api().voice_socket(&id, Channel::System).await,
        Ok("ws://speech.invalid/1".into())
    );
    let path = nexus_client::chat::VOICE_SOCKET;
    let no_channel = json!({ "purpose": "meeting", "meetingId": id });
    assert_eq!(
        code_of(raw(&fake, Method::Post, path, no_channel).await).1.as_deref(),
        Some("meeting_invalid")
    );
    fake.set_enabled(false);
    assert_eq!(
        fake.api().voice_socket(&id, Channel::Mic).await,
        Err(ApiError::Meeting(MeetingError::Disabled))
    );
}

#[tokio::test]
async fn the_calendar_read_takes_only_the_connectors_fields() {
    let fake = FakeGateway::on();
    let body = crate::calendar::request(chrono::Utc::now());
    assert_eq!(fake.api().calendar_events(body).await, Ok(json!({ "events": [] })));
    let path = nexus_client::connectors::GOOGLE_CALENDAR_EVENTS_READ;
    assert_eq!(
        code_of(raw(&fake, Method::Post, path, json!({ "time_min": "x" })).await).0,
        400
    );
}
