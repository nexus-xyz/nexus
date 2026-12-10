//! A fake Gateway that answers the meeting contract, in memory, for tests. It keeps the rules a client meets:
//!
//! - off answers 503 `meetings_disabled` on every route;
//! - one open capture per person (409 `meeting_capture_open`); a second member on the same event gets the meeting
//!   with `created: false`;
//! - heartbeats and turns while recording; turns also after the end (a late flush); 409 `meeting_not_recording`
//!   otherwise; 1 to 200 turns a post (400 `meeting_invalid`); a resent `seq` is skipped; a post counts as a heartbeat;
//! - a second end answers the meeting as it is;
//! - [`FakeGateway::sweep`] ends a meeting whose heartbeat is older than the timeout, marked partial;
//! - a meeting speech token only for the recorder of a recording meeting.
//!
//! Its clock is tokio's, so a test with paused time moves it.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use nexus_client::meetings::{
    Channel, CreateMeeting, EndReason, Meeting, MeetingCreated, MeetingError, MeetingHeartbeat, MeetingState,
    MeetingsStatus, Recorder, SeriesSettings, StopReason, Turn, TurnsAppended,
};

use crate::api::{Answer, ApiError, MeetingsApi};

/// The heartbeat timeout, as the contract sets it.
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(120);

/// One meeting the fake keeps.
#[derive(Clone, Debug)]
pub struct Kept {
    pub meeting: Meeting,
    pub event_id: Option<String>,
    pub heartbeat: Instant,
    pub turns: BTreeMap<u64, Turn>,
}

#[derive(Debug, Default)]
struct World {
    enabled: bool,
    offline: bool,
    meetings: Vec<Kept>,
    /// Events another member already captures: event id → their name.
    others: HashMap<String, String>,
    series: HashMap<String, SeriesSettings>,
    tokens: Vec<(String, Channel)>,
    refuse_tokens: bool,
    /// Where the speech sockets are; a test's local server, or nowhere.
    speech: Option<String>,
    calendar: Value,
    posts: usize,
}

/// The fake Gateway, signed in as `usr_me`.
#[derive(Clone, Default)]
pub struct FakeGateway {
    world: Arc<Mutex<World>>,
}

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl FakeGateway {
    /// Meetings on, nothing captured.
    pub fn on() -> FakeGateway {
        let fake = FakeGateway::default();
        fake.world().enabled = true;
        fake
    }

    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().expect("the fake's lock")
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.world().enabled = enabled;
    }

    /// The network drops (true) or comes back (false).
    pub fn set_offline(&self, offline: bool) {
        self.world().offline = offline;
    }

    /// Another member already captures `event_id`.
    pub fn captured_by(&self, event_id: &str, name: &str) {
        self.world().others.insert(event_id.into(), name.into());
    }

    pub fn set_series(&self, settings: SeriesSettings) {
        self.world().series.insert(settings.series_key.clone(), settings);
    }

    pub fn set_calendar(&self, answer: Value) {
        self.world().calendar = answer;
    }

    /// New speech tokens are refused from now on.
    pub fn refuse_tokens(&self) {
        self.world().refuse_tokens = true;
    }

    /// Hand out sockets on `base` (`ws://127.0.0.1:port`).
    pub fn set_speech(&self, base: &str) {
        self.world().speech = Some(base.into());
    }

    /// The meeting speech tokens handed out, in order.
    pub fn tokens(&self) -> Vec<(String, Channel)> {
        self.world().tokens.clone()
    }

    pub fn meetings(&self) -> Vec<Kept> {
        self.world().meetings.clone()
    }

    /// Answered turn posts.
    pub fn posts(&self) -> usize {
        self.world().posts
    }

    /// Delete a meeting, as the recorder or an admin would on the web.
    pub fn discard(&self, id: &str) {
        if let Some(kept) = self.world().meetings.iter_mut().find(|kept| kept.meeting.id == id) {
            kept.meeting.state = MeetingState::Discarded;
        }
    }

    /// End every meeting whose heartbeat is older than [`HEARTBEAT_TIMEOUT`], marked partial.
    pub fn sweep(&self) {
        let now = Instant::now();
        for kept in &mut self.world().meetings {
            if kept.meeting.state == MeetingState::Recording && now - kept.heartbeat >= HEARTBEAT_TIMEOUT {
                kept.meeting.state = MeetingState::Ended;
                kept.meeting.end_reason = Some(EndReason::NoHeartbeat);
                kept.meeting.partial = true;
                kept.meeting.ended_at = Some(now_text());
            }
        }
    }

    /// The call as the Gateway would answer it: off, offline, or `answer` with the world.
    fn call<T: Send + 'static>(&self, answer: impl FnOnce(&mut World) -> Result<T, ApiError>) -> Answer<T> {
        let mut world = self.world();
        let result = if world.offline {
            Err(ApiError::Network)
        } else if !world.enabled {
            Err(ApiError::Meeting(MeetingError::Disabled))
        } else {
            answer(&mut world)
        };
        Box::pin(async move { result })
    }
}

fn find<'a>(world: &'a mut World, id: &str) -> Result<&'a mut Kept, ApiError> {
    world
        .meetings
        .iter_mut()
        .find(|kept| kept.meeting.id == id && kept.meeting.state != MeetingState::Discarded)
        .ok_or(ApiError::Meeting(MeetingError::NotFound))
}

impl MeetingsApi for FakeGateway {
    fn status(&self) -> Answer<MeetingsStatus> {
        self.call(|world| {
            Ok(MeetingsStatus {
                enabled: true,
                ask_before_externals: false,
                max_seconds: 14_400,
                heartbeat_timeout_seconds: HEARTBEAT_TIMEOUT.as_secs(),
                recording: world
                    .meetings
                    .iter()
                    .find(|kept| kept.meeting.state == MeetingState::Recording)
                    .map(|kept| kept.meeting.id.clone()),
            })
        })
    }

    fn create(&self, create: CreateMeeting) -> Answer<MeetingCreated> {
        self.call(move |world| {
            if create.title.trim().is_empty() || create.title.chars().count() > 200 {
                return Err(ApiError::Meeting(MeetingError::Invalid));
            }
            let event_id = create.calendar.as_ref().map(|calendar| calendar.event_id.clone());
            let meeting = |id: String, recorder: Recorder, mine: bool| Meeting {
                id,
                title: create.title.clone(),
                state: MeetingState::Recording,
                recorder,
                mine,
                started_at: Some(now_text()),
                ended_at: None,
                end_reason: None,
                partial: false,
            };
            if let Some(name) = event_id.as_ref().and_then(|event| world.others.get(event)) {
                let recorder = Recorder {
                    user_id: "usr_other".into(),
                    name: name.clone(),
                };
                return Ok(MeetingCreated {
                    meeting: meeting("mtg_otherxxxxxx".into(), recorder, false),
                    created: false,
                });
            }
            if world
                .meetings
                .iter()
                .any(|kept| kept.meeting.state == MeetingState::Recording)
            {
                return Err(ApiError::Meeting(MeetingError::CaptureOpen));
            }
            let id = format!("mtg_{:012}", world.meetings.len());
            let recorder = Recorder {
                user_id: "usr_me".into(),
                name: "Me".into(),
            };
            let made = meeting(id, recorder, true);
            world.meetings.push(Kept {
                meeting: made.clone(),
                event_id,
                heartbeat: Instant::now(),
                turns: BTreeMap::new(),
            });
            Ok(MeetingCreated {
                meeting: made,
                created: true,
            })
        })
    }

    fn heartbeat(&self, id: &str) -> Answer<MeetingHeartbeat> {
        let id = id.to_string();
        self.call(move |world| {
            let kept = find(world, &id)?;
            if kept.meeting.state != MeetingState::Recording {
                return Err(ApiError::Meeting(MeetingError::NotRecording));
            }
            kept.heartbeat = Instant::now();
            Ok(MeetingHeartbeat {
                state: MeetingState::Recording,
                heartbeat_at: now_text(),
                ends_if_silent_at: now_text(),
                ends_by: now_text(),
            })
        })
    }

    fn turns(&self, id: &str, turns: Vec<Turn>) -> Answer<TurnsAppended> {
        let id = id.to_string();
        self.call(move |world| {
            if turns.is_empty() || turns.len() > 200 {
                return Err(ApiError::Meeting(MeetingError::Invalid));
            }
            let kept = find(world, &id)?;
            let state = kept.meeting.state;
            if !matches!(state, MeetingState::Recording | MeetingState::Ended) {
                return Err(ApiError::Meeting(MeetingError::NotRecording));
            }
            if state == MeetingState::Recording {
                kept.heartbeat = Instant::now();
            }
            let mut written = 0;
            for turn in turns {
                if let std::collections::btree_map::Entry::Vacant(slot) = kept.turns.entry(turn.seq) {
                    slot.insert(turn);
                    written += 1;
                }
            }
            world.posts += 1;
            Ok(TurnsAppended { written, state })
        })
    }

    fn end(&self, id: &str, reason: StopReason) -> Answer<Meeting> {
        let id = id.to_string();
        self.call(move |world| {
            let kept = find(world, &id)?;
            if kept.meeting.state == MeetingState::Recording {
                kept.meeting.state = MeetingState::Ended;
                kept.meeting.ended_at = Some(now_text());
                kept.meeting.end_reason = Some(match reason {
                    StopReason::Stopped => EndReason::Stopped,
                    StopReason::Silence => EndReason::Silence,
                    StopReason::MaxLength => EndReason::MaxLength,
                });
            }
            Ok(kept.meeting.clone())
        })
    }

    fn series(&self, key: &str) -> Answer<SeriesSettings> {
        let key = key.to_string();
        self.call(move |world| {
            Ok(world
                .series
                .get(&key)
                .cloned()
                .unwrap_or_else(|| SeriesSettings::defaults(&key)))
        })
    }

    fn voice_socket(&self, id: &str, channel: Channel) -> Answer<String> {
        let id = id.to_string();
        self.call(move |world| {
            if world.refuse_tokens {
                return Err(ApiError::Meeting(MeetingError::NotRecording));
            }
            let kept = find(world, &id)?;
            if kept.meeting.state != MeetingState::Recording {
                return Err(ApiError::Meeting(MeetingError::NotRecording));
            }
            world.tokens.push((id.clone(), channel));
            let base = world.speech.as_deref().unwrap_or("ws://speech.invalid");
            Ok(format!("{base}/{}", world.tokens.len()))
        })
    }

    fn calendar_events(&self, _body: Value) -> Answer<Value> {
        self.call(|world| {
            Ok(if world.calendar.is_null() {
                json!({ "events": [] })
            } else {
                world.calendar.clone()
            })
        })
    }
}
