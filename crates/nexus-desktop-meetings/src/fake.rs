//! A fake Gateway for tests that answers the meeting routes as the Gateway does, at the HTTP level: the same paths and
//! methods, the same success status (201 for a new capture), and every error in the Gateway's envelope,
//! `{"error": {"message", "type", "code"}}`, with the same status and `code`. The tests reach it through the real
//! [`Gateway`] adapter (`api.rs`), so a path, a body field or an answer that drifts from the Gateway fails them.
//!
//! The rules it keeps:
//!
//! - The switch off: 503 `meetings_disabled` on every meeting route, the status route too, and on a meeting speech token.
//! - The organization's policy off: the status route answers 200 with `enabled: false`; a create, heartbeat, turns
//!   post and meeting speech token answer 403 `meetings_policy_off`; an end still works.
//! - A body is a JSON object of at most 1,000,000 bytes (413 `request_too_large`). A field the body type does not name,
//!   a missing required field or a broken limit is 400 `meeting_invalid`.
//! - One open capture per person (409 `meeting_capture_open`). A second member on a captured event gets 200 with
//!   `created: false` and the capture as it is.
//! - Heartbeats while recording; turns while recording and after the end (a late flush); 409 `meeting_not_recording`
//!   otherwise. A resent `seq` is skipped. A turns post counts as a heartbeat.
//! - A second end answers the meeting as it is.
//! - [`FakeGateway::sweep`] ends a meeting whose heartbeat is older than the timeout, marked partial.
//!
//! Its clock is tokio's, so a test with paused time moves it.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{Map, Value, json};
use tokio::time::Instant;

use nexus_client::meetings::{
    Channel, CreateMeeting, EndReason, MAX_BODY_BYTES, Meeting, MeetingCreated, MeetingHeartbeat, MeetingState,
    MeetingsStatus, Recorder, SeriesSettings, StopReason, Turn, TurnsAppended,
};

use crate::api::{Answer, Gateway, MeetingsApi, Method, Transport};

/// The heartbeat timeout, as the Gateway sets it.
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(120);

/// One meeting the fake keeps.
#[derive(Clone, Debug)]
pub struct Kept {
    pub meeting: Meeting,
    pub event_id: Option<String>,
    pub calendar: Value,
    pub attendees: Value,
    pub heartbeat: Instant,
    pub turns: BTreeMap<u64, Turn>,
}

#[derive(Debug, Default)]
struct World {
    enabled: bool,
    policy_off: bool,
    offline: bool,
    meetings: Vec<Kept>,
    /// Events another member already captures: event id → their name, if the Gateway knows it.
    others: HashMap<String, Option<String>>,
    series: HashMap<String, SeriesSettings>,
    tokens: Vec<(String, Channel)>,
    refuse_tokens: bool,
    /// Where the speech sockets are; a test's local server, or nowhere.
    speech: Option<String>,
    calendar: Value,
    posts: usize,
    calls: Vec<(Method, String, u16)>,
}

/// The fake Gateway, signed in as `usr_me`.
#[derive(Clone, Default)]
pub struct FakeGateway {
    world: Arc<Mutex<World>>,
}

type Reply = (u16, Value);

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// The Gateway's error envelope; `type` follows the status as the Gateway sets it.
fn error(status: u16, code: &str, message: &str) -> Reply {
    let kind = match status {
        400 | 409 | 413 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found",
        429 => "rate_limit_error",
        503 => "not_configured",
        _ => "server_error",
    };
    (
        status,
        json!({ "error": { "message": message, "type": kind, "code": code } }),
    )
}

fn invalid(message: &str) -> Reply {
    error(400, "meeting_invalid", message)
}

fn ok(value: impl serde::Serialize) -> Reply {
    (200, serde_json::to_value(value).unwrap_or(Value::Null))
}

/// `body` as an object that names only `allowed` and holds every `required` field.
fn object<'a>(body: &'a Value, allowed: &[&str], required: &[&str]) -> Result<&'a Map<String, Value>, Reply> {
    let Some(fields) = body.as_object() else {
        return Err(error(400, "invalid_request", "the body is not a JSON object"));
    };
    if let Some(unknown) = fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(&format!("unknown field `{unknown}`")));
    }
    if let Some(missing) = required.iter().find(|key| !fields.contains_key(**key)) {
        return Err(invalid(&format!("missing field `{missing}`")));
    }
    Ok(fields)
}

fn text_within(value: Option<&Value>, min: usize, max: usize) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|text| (min..=max).contains(&text.chars().count()))
}

impl FakeGateway {
    /// Meetings on, nothing captured.
    pub fn on() -> FakeGateway {
        let fake = FakeGateway::default();
        fake.world().enabled = true;
        fake
    }

    /// The real adapter over this fake.
    pub fn api(&self) -> Arc<dyn MeetingsApi> {
        Gateway::over(Arc::new(self.clone()))
    }

    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.world.lock().expect("the fake's lock")
    }

    /// The `NEXUS_MEETINGS` switch.
    pub fn set_enabled(&self, enabled: bool) {
        self.world().enabled = enabled;
    }

    /// The organization's meetings policy turned off (true) or on.
    pub fn set_policy_off(&self, off: bool) {
        self.world().policy_off = off;
    }

    /// The network drops (true) or comes back (false).
    pub fn set_offline(&self, offline: bool) {
        self.world().offline = offline;
    }

    /// Another member already captures `event_id`; the Gateway may not know their name.
    pub fn captured_by(&self, event_id: &str, name: Option<&str>) {
        self.world().others.insert(event_id.into(), name.map(String::from));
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

    /// Every call that reached the fake: its method, path and status.
    pub fn calls(&self) -> Vec<(Method, String, u16)> {
        self.world().calls.clone()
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

    /// One call's status and body, as the Gateway answers it.
    fn respond(&self, method: Method, path: &str, body: &Value) -> Reply {
        if serde_json::to_vec(body).map_or(0, |bytes| bytes.len()) > MAX_BODY_BYTES {
            return error(413, "request_too_large", "the body is too large");
        }
        let mut world = self.world();
        if path == nexus_client::chat::VOICE_SOCKET && method == Method::Post {
            return voice_token(&mut world, body);
        }
        if path == nexus_client::connectors::GOOGLE_CALENDAR_EVENTS_READ && method == Method::Post {
            return calendar(&world, body);
        }
        let Some(rest) = path.strip_prefix(nexus_client::meetings::MEETINGS) else {
            return error(404, "not_found", "no such endpoint");
        };
        if !world.enabled {
            return error(503, "meetings_disabled", "meetings are off");
        }
        let parts: Vec<&str> = rest.split('/').skip(1).collect();
        match (method, parts.as_slice()) {
            (Method::Get, ["status"]) => status(&world),
            (Method::Post, []) => create(&mut world, body),
            (Method::Get, ["series", key]) => ok(world
                .series
                .get(*key)
                .cloned()
                .unwrap_or_else(|| SeriesSettings::defaults(key))),
            (Method::Post, [id, "heartbeat"]) => heartbeat(&mut world, id, body),
            (Method::Post, [id, "turns"]) => turns(&mut world, id, body),
            (Method::Post, [id, "end"]) => end(&mut world, id, body),
            _ => error(404, "not_found", "no such endpoint"),
        }
    }
}

fn find<'a>(world: &'a mut World, id: &str) -> Result<&'a mut Kept, Reply> {
    world
        .meetings
        .iter_mut()
        .find(|kept| kept.meeting.id == id && kept.meeting.state != MeetingState::Discarded)
        .ok_or_else(|| error(404, "meeting_not_found", "no such meeting"))
}

fn policy(world: &World) -> Result<(), Reply> {
    match world.policy_off {
        true => Err(error(
            403,
            "meetings_policy_off",
            "the organization turned meetings off",
        )),
        false => Ok(()),
    }
}

/// The meeting as the Gateway writes it: every field, an optional one as `null`.
fn render(kept: &Kept) -> Value {
    let meeting = &kept.meeting;
    json!({
        "id": meeting.id, "title": meeting.title, "state": meeting.state, "source": "desktop",
        "recorder": meeting.recorder, "mine": meeting.mine, "calendar": kept.calendar, "attendees": kept.attendees,
        "startedAt": meeting.started_at, "heartbeatAt": now_text(), "endedAt": meeting.ended_at,
        "endReason": meeting.end_reason, "partial": meeting.partial, "failure": null, "summaryAttempts": 0,
        "turnCount": kept.turns.len(), "publicLinkAt": null, "createdAt": meeting.started_at, "updatedAt": now_text(),
    })
}

fn status(world: &World) -> Reply {
    ok(MeetingsStatus {
        enabled: !world.policy_off,
        ask_before_externals: false,
        max_seconds: 14_400,
        heartbeat_timeout_seconds: HEARTBEAT_TIMEOUT.as_secs(),
        recording: world
            .meetings
            .iter()
            .find(|kept| kept.meeting.state == MeetingState::Recording)
            .map(|kept| kept.meeting.id.clone()),
    })
}

fn create(world: &mut World, body: &Value) -> Reply {
    let fields = match object(
        body,
        &["title", "source", "calendar", "attendees", "startedAt"],
        &["title"],
    ) {
        Ok(fields) => fields,
        Err(reply) => return reply,
    };
    if !text_within(fields.get("title"), 1, 200) {
        return invalid("a title is 1 to 200 characters");
    }
    let calendar = fields.get("calendar").cloned().unwrap_or(Value::Null);
    if !calendar.is_null() {
        let allowed = ["connector", "eventId", "seriesKey", "startsAt", "endsAt", "meetingUrl"];
        if let Err(reply) = object(&calendar, &allowed, &["connector", "eventId"]) {
            return reply;
        }
    }
    let attendees = fields.get("attendees").cloned().unwrap_or(json!([]));
    let Some(list) = attendees.as_array().filter(|list| list.len() <= 200) else {
        return invalid("at most 200 attendees");
    };
    for attendee in list {
        if let Err(reply) = object(attendee, &["email", "name", "organizer"], &["email"]) {
            return reply;
        }
    }
    // Every field is checked: the typed body must read too.
    let Ok(create) = serde_json::from_value::<CreateMeeting>(body.clone()) else {
        return invalid("the body does not read");
    };
    if let Err(reply) = policy(world) {
        return reply;
    }
    let event_id = create.calendar.as_ref().map(|calendar| calendar.event_id.clone());
    let attendees = json!(
        create
            .attendees
            .iter()
            .map(|attendee| json!({
                "email": attendee.email, "name": attendee.name, "userId": null,
                "organizer": attendee.organizer.unwrap_or(false),
            }))
            .collect::<Vec<_>>()
    );
    let kept = |id: String, recorder: Recorder, mine: bool| Kept {
        meeting: Meeting {
            id,
            title: create.title.clone(),
            state: MeetingState::Recording,
            recorder,
            mine,
            started_at: Some(now_text()),
            ended_at: None,
            end_reason: None,
            partial: false,
        },
        event_id: event_id.clone(),
        calendar: calendar.clone(),
        attendees: attendees.clone(),
        heartbeat: Instant::now(),
        turns: BTreeMap::new(),
    };
    if let Some(name) = event_id.as_ref().and_then(|event| world.others.get(event)) {
        let recorder = Recorder {
            user_id: "usr_other".into(),
            name: name.clone(),
        };
        let other = kept("mtg_otherxxxxxx".into(), recorder, false);
        return (200, with_created(render(&other), false));
    }
    if world
        .meetings
        .iter()
        .any(|kept| kept.meeting.state == MeetingState::Recording)
    {
        return error(409, "meeting_capture_open", "you already record another meeting");
    }
    let recorder = Recorder {
        user_id: "usr_me".into(),
        name: Some("Me".into()),
    };
    let made = kept(format!("mtg_{:012}", world.meetings.len()), recorder, true);
    let answer = with_created(render(&made), true);
    world.meetings.push(made);
    (201, answer)
}

fn with_created(mut meeting: Value, created: bool) -> Value {
    meeting["created"] = json!(created);
    meeting
}

fn heartbeat(world: &mut World, id: &str, body: &Value) -> Reply {
    if let Err(reply) = object(body, &[], &[]) {
        return reply;
    }
    if let Err(reply) = policy(world) {
        return reply;
    }
    let kept = match find(world, id) {
        Ok(kept) => kept,
        Err(reply) => return reply,
    };
    if kept.meeting.state != MeetingState::Recording {
        return error(409, "meeting_not_recording", "the meeting no longer records");
    }
    kept.heartbeat = Instant::now();
    ok(MeetingHeartbeat {
        state: MeetingState::Recording,
        heartbeat_at: now_text(),
        ends_if_silent_at: now_text(),
        ends_by: now_text(),
    })
}

fn turns(world: &mut World, id: &str, body: &Value) -> Reply {
    let fields = match object(body, &["turns"], &["turns"]) {
        Ok(fields) => fields,
        Err(reply) => return reply,
    };
    let Some(list) = fields["turns"]
        .as_array()
        .filter(|list| (1..=200).contains(&list.len()))
    else {
        return invalid("1 to 200 turns");
    };
    let allowed = ["seq", "channel", "speaker", "startMs", "endMs", "text"];
    let mut posted = Vec::new();
    for turn in list {
        if let Err(reply) = object(turn, &allowed, &allowed) {
            return reply;
        }
        if !text_within(turn.get("speaker"), 1, 32) || !text_within(turn.get("text"), 1, 10_000) {
            return invalid("a speaker is 1 to 32 characters, a text 1 to 10,000");
        }
        let Ok(turn) = serde_json::from_value::<Turn>(turn.clone()) else {
            return invalid("a turn does not read");
        };
        posted.push(turn);
    }
    if let Err(reply) = policy(world) {
        return reply;
    }
    let kept = match find(world, id) {
        Ok(kept) => kept,
        Err(reply) => return reply,
    };
    let state = kept.meeting.state;
    if !matches!(state, MeetingState::Recording | MeetingState::Ended) {
        return error(409, "meeting_not_recording", "the meeting no longer takes turns");
    }
    if state == MeetingState::Recording {
        kept.heartbeat = Instant::now();
    }
    let mut written = 0;
    for turn in posted {
        if let std::collections::btree_map::Entry::Vacant(slot) = kept.turns.entry(turn.seq) {
            slot.insert(turn);
            written += 1;
        }
    }
    world.posts += 1;
    ok(TurnsAppended { written, state })
}

fn end(world: &mut World, id: &str, body: &Value) -> Reply {
    let fields = match object(body, &["reason"], &["reason"]) {
        Ok(fields) => fields,
        Err(reply) => return reply,
    };
    let Ok(reason) = serde_json::from_value::<StopReason>(fields["reason"].clone()) else {
        return invalid("a reason is stopped, silence or max_length");
    };
    // Not refused by the policy: a capture in progress always ends.
    let kept = match find(world, id) {
        Ok(kept) => kept,
        Err(reply) => return reply,
    };
    if kept.meeting.state == MeetingState::Recording {
        kept.meeting.state = MeetingState::Ended;
        kept.meeting.ended_at = Some(now_text());
        kept.meeting.end_reason = Some(match reason {
            StopReason::Stopped => EndReason::Stopped,
            StopReason::Silence => EndReason::Silence,
            StopReason::MaxLength => EndReason::MaxLength,
        });
    }
    (200, render(kept))
}

fn voice_token(world: &mut World, body: &Value) -> Reply {
    let fields = match object(body, &["purpose", "channel", "meetingId"], &[]) {
        Ok(fields) => fields,
        Err(reply) => return reply,
    };
    if fields.get("purpose").and_then(Value::as_str) != Some("meeting") {
        return invalid("this fake hands out meeting tokens only");
    }
    if !world.enabled {
        return error(503, "meetings_disabled", "meetings are off");
    }
    let channel = fields
        .get("channel")
        .and_then(|channel| serde_json::from_value::<Channel>(channel.clone()).ok());
    let id = fields.get("meetingId").and_then(Value::as_str).map(String::from);
    let (Some(channel), Some(id)) = (channel, id) else {
        return invalid("a meeting token names its channel and its meeting");
    };
    if let Err(reply) = policy(world) {
        return reply;
    }
    let refused = world.refuse_tokens;
    let kept = match find(world, &id) {
        Ok(kept) => kept,
        Err(reply) => return reply,
    };
    if refused || kept.meeting.state != MeetingState::Recording {
        return error(409, "meeting_not_recording", "the meeting no longer records");
    }
    world.tokens.push((id, channel));
    let base = world.speech.as_deref().unwrap_or("ws://speech.invalid");
    let url = format!("{base}/{}", world.tokens.len());
    ok(json!({
        "token": "tok", "url": url, "sampleRate": 16_000, "expiresInSeconds": 60, "maxSessionSeconds": 3_600,
    }))
}

fn calendar(world: &World, body: &Value) -> Reply {
    let allowed = [
        "user",
        "calendar_id",
        "time_min",
        "time_max",
        "q",
        "max_results",
        "page_token",
    ];
    if let Err(reply) = object(body, &allowed, &["time_min", "time_max"]) {
        return reply;
    }
    match world.calendar.is_null() {
        true => ok(json!({ "events": [] })),
        false => ok(world.calendar.clone()),
    }
}

impl Transport for FakeGateway {
    fn send(
        &self,
        method: Method,
        path: String,
        body: Value,
    ) -> BoxFuture<'static, Result<Value, nexus_client::Error>> {
        let result = if self.world().offline {
            Err(nexus_client::Error::Transport(nexus_client::Transport::Unreachable(
                "the fake is offline".into(),
            )))
        } else {
            let (status, answer) = self.respond(method, &path, &body);
            self.world().calls.push((method, path, status));
            match status {
                200..=299 => Ok(answer),
                _ => Err(nexus_client::Error::from(nexus_client::error::core_error(
                    status, &answer,
                ))),
            }
        };
        Box::pin(async move { result })
    }
}

/// The fake through the real adapter, so a test can hand it where a [`MeetingsApi`] goes.
impl MeetingsApi for FakeGateway {
    fn status(&self) -> Answer<MeetingsStatus> {
        self.api().status()
    }
    fn create(&self, body: CreateMeeting) -> Answer<MeetingCreated> {
        self.api().create(body)
    }
    fn heartbeat(&self, id: &str) -> Answer<MeetingHeartbeat> {
        self.api().heartbeat(id)
    }
    fn turns(&self, id: &str, turns: Vec<Turn>) -> Answer<TurnsAppended> {
        self.api().turns(id, turns)
    }
    fn end(&self, id: &str, reason: StopReason) -> Answer<Meeting> {
        self.api().end(id, reason)
    }
    fn series(&self, key: &str) -> Answer<SeriesSettings> {
        self.api().series(key)
    }
    fn voice_socket(&self, id: &str, channel: Channel) -> Answer<String> {
        self.api().voice_socket(id, channel)
    }
    fn calendar_events(&self, body: Value) -> Answer<Value> {
        self.api().calendar_events(body)
    }
}

#[cfg(test)]
#[path = "fake_tests.rs"]
mod tests;
