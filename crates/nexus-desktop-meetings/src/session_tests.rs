use std::sync::Mutex;

use nexus_client::meetings::{EndReason, MeetingState};
use serde_json::json;

use super::*;
use crate::calendar::untitled_create;
use crate::capture::{Ending, System, SystemOff};
use crate::fake::{FakeGateway, HEARTBEAT_TIMEOUT};
use crate::streams::FakeStreams;

const HOURS_4: Duration = Duration::from_secs(4 * 3600);

struct Rig {
    fake: FakeGateway,
    streams: FakeStreams,
    notes: Arc<Mutex<Vec<Note>>>,
    capture: Capture,
}

fn plan() -> Plan {
    Plan {
        create: untitled_create("Daily"),
        max: HOURS_4,
        event_ends_in: None,
    }
}

async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

async fn wait(time: Duration) {
    tokio::time::sleep(time).await;
    settle().await;
}

async fn rig_with(fake: FakeGateway, plan: Plan) -> Rig {
    let streams = FakeStreams::default();
    let notes = Arc::new(Mutex::new(Vec::new()));
    let noted = notes.clone();
    let capture = Capture::start(
        &tokio::runtime::Handle::current(),
        Arc::new(fake.clone()),
        Arc::new(streams.clone()),
        plan,
        Arc::new(move |note| noted.lock().expect("notes").push(note)),
    );
    settle().await;
    Rig {
        fake,
        streams,
        notes,
        capture,
    }
}

/// A capture that records: created, streams open, the microphone open.
async fn recording() -> Rig {
    let rig = rig_with(FakeGateway::on(), plan()).await;
    rig.streams.play(StreamEvent::MicOpened);
    rig.streams.play(StreamEvent::System(System::On));
    rig.streams.play(StreamEvent::Socket(Channel::Mic));
    rig.streams.play(StreamEvent::Socket(Channel::System));
    settle().await;
    rig
}

fn say(rig: &Rig, channel: Channel, order: i64, text: &str) {
    let message = json!({
        "type": "Turn", "turn_order": order, "end_of_turn": true, "turn_is_formatted": true,
        "transcript": text, "speaker_label": "A",
        "words": [ { "text": text, "start": 100, "end": 800 } ],
    });
    rig.streams.play(StreamEvent::Message(channel, message.to_string()));
}

fn state(rig: &Rig) -> State {
    rig.capture.snapshot().state
}

fn gateway_turns(rig: &Rig) -> Vec<(u64, Channel, String)> {
    rig.fake.meetings()[0]
        .turns
        .values()
        .map(|turn| (turn.seq, turn.channel, turn.text.clone()))
        .collect()
}

fn meeting_state(rig: &Rig) -> (MeetingState, Option<EndReason>, bool) {
    let meeting = &rig.fake.meetings()[0].meeting;
    (meeting.state, meeting.end_reason, meeting.partial)
}

#[tokio::test(start_paused = true)]
async fn a_capture_records_posts_turns_every_five_seconds_and_ends_on_stop() {
    let rig = recording().await;
    assert_eq!(rig.streams.opened_for(), ["mtg_000000000000"]);
    assert!(matches!(state(&rig), State::Recording { system: System::On, .. }));
    assert_eq!(rig.notes.lock().expect("notes").as_slice(), [Note::Recording]);

    say(&rig, Channel::Mic, 0, "Morning.");
    say(&rig, Channel::System, 0, "Hi all.");
    settle().await;
    assert_eq!(rig.fake.posts(), 0, "nothing goes out before the tick");
    wait(TICK).await;
    assert_eq!(
        gateway_turns(&rig),
        [
            (0, Channel::Mic, "Morning.".into()),
            (1, Channel::System, "Hi all.".into())
        ]
    );
    assert_eq!(rig.fake.posts(), 1, "one post carries both");

    rig.capture.stop();
    settle().await;
    assert!(!rig.streams.is_open(), "the streams close at once");
    assert_eq!(
        state(&rig),
        State::Ended {
            meeting: Started {
                id: "mtg_000000000000".into(),
                title: "Daily".into()
            },
            ending: Ending::Stopped(StopReason::Stopped),
        }
    );
    assert_eq!(
        meeting_state(&rig),
        (MeetingState::Ended, Some(EndReason::Stopped), false)
    );
}

#[tokio::test(start_paused = true)]
async fn heartbeats_keep_a_quiet_meeting_alive_past_the_timeout() {
    let rig = recording().await;
    for _ in 0..10 {
        wait(Duration::from_secs(30)).await;
        rig.fake.sweep();
    }
    assert_eq!(meeting_state(&rig).0, MeetingState::Recording);
    assert!(matches!(state(&rig), State::Recording { .. }));
}

#[tokio::test(start_paused = true)]
async fn turns_wait_in_memory_through_a_network_drop_and_go_out_once() {
    let rig = recording().await;
    rig.fake.set_offline(true);
    say(&rig, Channel::Mic, 0, "One.");
    say(&rig, Channel::Mic, 1, "Two.");
    wait(TICK * 4).await;
    assert_eq!(rig.capture.snapshot().unsent, 2);
    assert!(
        matches!(state(&rig), State::Recording { .. }),
        "a dropped network does not stop it"
    );
    rig.fake.set_offline(false);
    say(&rig, Channel::System, 0, "Three.");
    wait(TICK).await;
    let seqs: Vec<u64> = gateway_turns(&rig).iter().map(|turn| turn.0).collect();
    assert_eq!(seqs, [0, 1, 2]);
    assert_eq!(rig.capture.snapshot().unsent, 0);
}

#[tokio::test(start_paused = true)]
async fn a_heartbeat_answering_not_recording_stops_at_once() {
    let rig = recording().await;
    rig.fake.discard("mtg_000000000000");
    wait(HEARTBEAT_EVERY).await;
    assert!(matches!(
        state(&rig),
        State::Ended {
            ending: Ending::ByGateway,
            ..
        }
    ));
    assert!(!rig.streams.is_open());
}

#[tokio::test(start_paused = true)]
async fn a_post_that_finds_the_meeting_ended_stops_the_capture() {
    let rig = recording().await;
    // Ended elsewhere (the Gateway's sweep, or the web): the post is still taken, as a late flush.
    rig.fake
        .end("mtg_000000000000", StopReason::Stopped)
        .await
        .expect("ends");
    say(&rig, Channel::Mic, 0, "Still here?");
    wait(TICK).await;
    assert_eq!(gateway_turns(&rig).len(), 1);
    assert!(matches!(
        state(&rig),
        State::Ended {
            ending: Ending::ByGateway,
            ..
        }
    ));
    assert!(!rig.streams.is_open());
}

#[tokio::test(start_paused = true)]
async fn turns_left_at_the_end_flush_late_once_the_network_is_back() {
    let rig = recording().await;
    say(&rig, Channel::Mic, 0, "Last words.");
    settle().await;
    rig.fake.set_offline(true);
    rig.capture.stop();
    settle().await;
    assert!(matches!(state(&rig), State::Ended { .. }));
    assert_eq!(rig.capture.snapshot().unsent, 1);
    // The end never reached the Gateway: its heartbeat timeout ends the meeting, marked partial.
    wait(HEARTBEAT_TIMEOUT).await;
    rig.fake.sweep();
    assert_eq!(
        meeting_state(&rig),
        (MeetingState::Ended, Some(EndReason::NoHeartbeat), true)
    );
    rig.fake.set_offline(false);
    wait(TICK).await;
    assert_eq!(gateway_turns(&rig), [(0, Channel::Mic, "Last words.".into())]);
    assert_eq!(rig.capture.snapshot().unsent, 0);
}

#[tokio::test(start_paused = true)]
async fn a_refused_create_fails_and_opens_no_stream() {
    let off = FakeGateway::default();
    let rig = rig_with(off, plan()).await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::Disabled
        }
    );
    assert!(rig.streams.opened_for().is_empty());

    let fake = FakeGateway::on();
    fake.create(untitled_create("Other")).await.expect("an open capture");
    let rig = rig_with(fake, plan()).await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::CaptureOpen
        }
    );
}

#[tokio::test(start_paused = true)]
async fn another_member_capturing_the_event_shows_their_name() {
    let fake = FakeGateway::on();
    fake.captured_by("evt_1", Some("Ana"));
    let mut create = untitled_create("Daily");
    create.calendar = Some(nexus_client::meetings::CalendarEvent {
        connector: "google-calendar".into(),
        event_id: "evt_1".into(),
        series_key: None,
        starts_at: None,
        ends_at: None,
        meeting_url: None,
    });
    let rig = rig_with(fake, Plan { create, ..plan() }).await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::OtherRecorder("Ana".into())
        }
    );
    assert!(rig.streams.opened_for().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_refused_microphone_ends_the_meeting_and_fails() {
    let rig = rig_with(FakeGateway::on(), plan()).await;
    rig.streams.play(StreamEvent::MicFailed(Failure::MicRefused));
    settle().await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::MicRefused
        }
    );
    assert!(!rig.streams.is_open());
    assert_eq!(meeting_state(&rig).0, MeetingState::Ended);
}

#[tokio::test(start_paused = true)]
async fn the_tap_dying_mid_meeting_keeps_the_microphone_and_says_so() {
    let rig = recording().await;
    rig.streams.play(StreamEvent::System(System::Off(SystemOff::Died)));
    say(&rig, Channel::Mic, 0, "Can you hear me?");
    wait(TICK).await;
    assert!(matches!(
        state(&rig),
        State::Recording {
            system: System::Off(SystemOff::Died),
            ..
        }
    ));
    assert_eq!(gateway_turns(&rig).len(), 1);
    assert_eq!(
        rig.notes.lock().expect("notes").as_slice(),
        [Note::Recording, Note::SystemAudioLost]
    );
}

#[tokio::test(start_paused = true)]
async fn a_speech_connection_that_does_not_come_back_fails_the_capture() {
    let rig = recording().await;
    rig.streams.play(StreamEvent::MicFailed(Failure::SpeechLost));
    settle().await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::SpeechLost
        }
    );
    assert_eq!(meeting_state(&rig).0, MeetingState::Ended);
}

#[tokio::test(start_paused = true)]
async fn quitting_while_recording_sends_the_last_turns_and_ends() {
    let rig = recording().await;
    say(&rig, Channel::Mic, 0, "Bye.");
    settle().await;
    rig.capture.quit().await.expect("the quit answers");
    assert!(!rig.streams.is_open());
    assert_eq!(gateway_turns(&rig).len(), 1);
    assert_eq!(meeting_state(&rig).0, MeetingState::Ended);
    assert!(matches!(
        state(&rig),
        State::Ended {
            ending: Ending::Quit,
            ..
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn quitting_offline_answers_in_time_and_the_gateway_ends_it_by_timeout() {
    let rig = recording().await;
    rig.fake.set_offline(true);
    let asked = Instant::now();
    rig.capture.quit().await.expect("the quit answers");
    assert!(asked.elapsed() <= QUIT_DEADLINE);
    wait(HEARTBEAT_TIMEOUT).await;
    rig.fake.set_offline(false);
    rig.fake.sweep();
    assert_eq!(
        meeting_state(&rig),
        (MeetingState::Ended, Some(EndReason::NoHeartbeat), true)
    );
    // Nothing resumes: no heartbeat, no stream.
    wait(HEARTBEAT_EVERY * 2).await;
    assert_eq!(rig.streams.opened_for().len(), 1);
    assert!(!rig.streams.is_open());
}

#[tokio::test(start_paused = true)]
async fn the_longest_capture_stops_by_itself() {
    let rig = rig_with(
        FakeGateway::on(),
        Plan {
            max: Duration::from_secs(60),
            ..plan()
        },
    )
    .await;
    rig.streams.play(StreamEvent::MicOpened);
    wait(Duration::from_secs(61)).await;
    assert_eq!(
        meeting_state(&rig),
        (MeetingState::Ended, Some(EndReason::MaxLength), false)
    );
}

#[tokio::test(start_paused = true)]
async fn ten_quiet_minutes_after_the_event_stop_it() {
    let rig = rig_with(
        FakeGateway::on(),
        Plan {
            event_ends_in: Some(Duration::from_secs(15 * 60)),
            ..plan()
        },
    )
    .await;
    rig.streams.play(StreamEvent::MicOpened);
    rig.streams.play(StreamEvent::Socket(Channel::Mic));
    wait(Duration::from_secs(20 * 60)).await;
    say(&rig, Channel::Mic, 0, "One more thing.");
    wait(Duration::from_secs(9 * 60)).await;
    assert!(
        matches!(state(&rig), State::Recording { .. }),
        "spoken nine minutes ago"
    );
    wait(Duration::from_secs(70)).await;
    assert_eq!(meeting_state(&rig).1, Some(EndReason::Silence));
}

#[tokio::test(start_paused = true)]
async fn dismiss_after_the_end_leaves_the_capture_idle() {
    let rig = recording().await;
    rig.capture.stop();
    settle().await;
    rig.capture.dismiss();
    settle().await;
    assert_eq!(state(&rig), State::Idle);
}

#[test]
fn a_plan_takes_the_events_title_end_and_the_gateways_limit() {
    let event = crate::calendar::Item {
        id: "abc_20261210T150000Z".into(),
        summary: Some("Daily".into()),
        start: Some(crate::calendar::When {
            date_time: Some("2026-12-10T15:00:00Z".into()),
            date: None,
        }),
        end: Some(crate::calendar::When {
            date_time: Some("2026-12-10T15:15:00Z".into()),
            date: None,
        }),
        ..Default::default()
    };
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-10T15:01:00Z")
        .expect("a time")
        .with_timezone(&chrono::Utc);
    let plan = Plan::new(Some(&event), "ignored", 14_400, now);
    assert_eq!(plan.title(), "Daily");
    assert_eq!(plan.max, HOURS_4);
    assert_eq!(plan.event_ends_in, Some(Duration::from_secs(14 * 60)));
    let by_hand = Plan::new(None, "Design review", 60, now);
    assert_eq!((by_hand.title(), by_hand.event_ends_in), ("Design review", None));
    assert_eq!(by_hand.create.calendar, None);
}

#[tokio::test(start_paused = true)]
async fn the_organization_turning_meetings_off_mid_capture_stops_and_ends_it() {
    let rig = recording().await;
    say(&rig, Channel::Mic, 0, "Before the switch.");
    settle().await;
    rig.fake.set_policy_off(true);
    wait(HEARTBEAT_EVERY).await;
    // Heartbeats and turns are refused (403), the end is not: the meeting ends as stopped, and the streams close.
    assert!(matches!(
        state(&rig),
        State::Ended {
            ending: Ending::Stopped(StopReason::Stopped),
            ..
        }
    ));
    assert!(!rig.streams.is_open());
    assert_eq!(
        meeting_state(&rig),
        (MeetingState::Ended, Some(EndReason::Stopped), false)
    );
    // The turns post (every 5 s) or the heartbeat (every 30 s) meets the 403 first, whichever comes first.
    let refused = rig.fake.calls().into_iter().find(|(_, _, status)| *status == 403);
    assert!(
        refused.is_some_and(|(_, path, _)| path.ends_with("/turns") || path.ends_with("/heartbeat")),
        "{:?}",
        rig.fake.calls()
    );
}

#[tokio::test(start_paused = true)]
async fn another_members_capture_without_a_name_still_says_someone_takes_notes() {
    let fake = FakeGateway::on();
    fake.captured_by("evt_1", None);
    let mut create = untitled_create("Daily");
    create.calendar = Some(nexus_client::meetings::CalendarEvent {
        connector: "google-calendar".into(),
        event_id: "evt_1".into(),
        series_key: Some("evt_1".into()),
        starts_at: None,
        ends_at: None,
        meeting_url: None,
    });
    let rig = rig_with(fake, Plan { create, ..plan() }).await;
    assert_eq!(
        state(&rig),
        State::Failed {
            failure: Failure::OtherRecorder(ANOTHER_MEMBER.into())
        }
    );
}
