use serde_json::{Value, json};

use super::*;

fn round_trip<T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(body: Value) -> T {
    let read: T = serde_json::from_value(body.clone()).expect("the body reads");
    assert_eq!(serde_json::to_value(&read).expect("it writes"), body);
    read
}

#[test]
fn paths_name_each_route_once_and_encode_segments() {
    assert_eq!(STATUS, "/v1/meetings/status");
    assert_eq!(MEETINGS, "/v1/meetings");
    assert_eq!(heartbeat("mtg_0123456789ab"), "/v1/meetings/mtg_0123456789ab/heartbeat");
    assert_eq!(turns("mtg_0123456789ab"), "/v1/meetings/mtg_0123456789ab/turns");
    assert_eq!(end("mtg_0123456789ab"), "/v1/meetings/mtg_0123456789ab/end");
    assert_eq!(series("evt 1/x"), "/v1/meetings/series/evt%201%2Fx");
}

#[test]
fn every_error_code_reads_back_with_its_status() {
    let all = [
        (MeetingError::Disabled, 503),
        (MeetingError::PolicyOff, 403),
        (MeetingError::Invalid, 400),
        (MeetingError::NotFound, 404),
        (MeetingError::RecorderOnly, 403),
        (MeetingError::CaptureOpen, 409),
        (MeetingError::NotRecording, 409),
        (MeetingError::StateConflict, 409),
    ];
    for (error, status) in all {
        assert_eq!(MeetingError::from_code(error.code()), Some(error));
        assert_eq!(error.status(), status);
    }
    assert_eq!(MeetingError::from_code("meeting_summarized"), None);
}

#[test]
fn status_reads_on_and_the_meeting_in_progress() {
    let status: MeetingsStatus = round_trip(json!({
        "enabled": true, "askBeforeExternals": false, "maxSeconds": 14400,
        "heartbeatTimeoutSeconds": 120, "recording": "mtg_0123456789ab",
    }));
    assert!(status.enabled);
    assert_eq!(status.recording.as_deref(), Some("mtg_0123456789ab"));
}

#[test]
fn a_create_names_the_event_and_leaves_the_start_to_the_gateway() {
    let create: CreateMeeting = round_trip(json!({
        "title": "Daily", "source": "desktop",
        "calendar": { "connector": "google-calendar", "eventId": "evt_1_20261210", "seriesKey": "evt_1",
                      "startsAt": "2026-12-10T15:00:00Z", "endsAt": "2026-12-10T15:15:00Z", "meetingUrl": null },
        "attendees": [ { "email": "ana@example.com", "name": "Ana", "organizer": true },
                       { "email": "guest@example.org" } ],
        "startedAt": null,
    }));
    assert_eq!(create.source, Source::Desktop);
    assert_eq!(create.attendees.len(), 2);
}

#[test]
fn created_is_a_meeting_plus_whether_this_call_made_it() {
    let body = json!({
        "id": "mtg_0123456789ab", "title": "Daily", "state": "recording", "source": "desktop",
        "recorder": { "userId": "usr_ana", "name": "Ana" }, "mine": false,
        "calendar": null, "attendees": [], "startedAt": "2026-12-10T15:01:00.000Z",
        "heartbeatAt": "2026-12-10T15:01:00.000Z", "endedAt": null, "endReason": null, "partial": false,
        "failure": null, "summaryAttempts": 0, "turnCount": 0, "publicLinkAt": null,
        "createdAt": "2026-12-10T15:01:00.000Z", "updatedAt": "2026-12-10T15:01:00.000Z", "created": false,
    });
    let created: MeetingCreated = serde_json::from_value(body).expect("reads");
    assert!(!created.created);
    assert!(!created.meeting.mine);
    assert_eq!(created.meeting.recorder.name.as_deref(), Some("Ana"));
    assert_eq!(created.meeting.state, MeetingState::Recording);
}

#[test]
fn turns_heartbeat_and_end_bodies_match_the_contract() {
    let append: AppendTurns = round_trip(json!({ "turns": [
        { "seq": 0, "channel": "mic", "speaker": "A", "startMs": 0, "endMs": 4200, "text": "Morning." },
        { "seq": 1, "channel": "system", "speaker": "B", "startMs": 3900, "endMs": 9000, "text": "Hi all." },
    ]}));
    assert_eq!(append.turns[1].channel, Channel::System);
    let _: TurnsAppended = round_trip(json!({ "written": 2, "state": "recording" }));
    let _: MeetingHeartbeat = round_trip(json!({
        "state": "recording", "heartbeatAt": "2026-12-10T15:02:00.000Z",
        "endsIfSilentAt": "2026-12-10T15:04:00.000Z", "endsBy": "2026-12-10T19:01:00.000Z",
    }));
    let _: EndMeeting = round_trip(json!({ "reason": "max_length" }));
}

#[test]
fn series_defaults_match_what_the_gateway_answers_for_an_unsaved_series() {
    let defaults: SeriesSettings = round_trip(json!({
        "seriesKey": "evt_1", "title": null, "autoStart": false, "sendToMembers": true, "alwaysSendTo": [],
        "slackChannel": null, "preMeetingNotice": false, "updatedAt": null,
    }));
    assert_eq!(defaults, SeriesSettings::defaults("evt_1"));
}

#[test]
fn a_meeting_token_asks_for_one_channel_of_one_meeting() {
    let _: MeetingVoiceToken = round_trip(json!({ "purpose": "meeting", "channel": "system", "meetingId": "mtg_x" }));
    assert_eq!(
        serde_json::to_value(MeetingVoiceToken::new("mtg_x", Channel::Mic)).expect("writes"),
        json!({ "purpose": "meeting", "channel": "mic", "meetingId": "mtg_x" })
    );
}

#[test]
fn a_recorder_without_a_name_still_reads() {
    let meeting: Meeting = serde_json::from_value(json!({
        "id": "mtg_0123456789ab", "title": "Daily", "state": "ended", "recorder": { "userId": "usr_x", "name": null },
        "mine": false, "startedAt": "2026-12-10T15:01:00.000Z", "endedAt": null, "endReason": "no_heartbeat",
        "partial": true,
    }))
    .expect("reads");
    assert_eq!(meeting.recorder.name, None);
    assert_eq!(meeting.end_reason, Some(EndReason::NoHeartbeat));
}
