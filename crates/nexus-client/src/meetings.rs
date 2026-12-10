//! Gateway's meeting routes, as far as a client that captures meetings needs them: whether meetings are on for the
//! caller, the capture's lifecycle (create, heartbeat, turns, end), a series' settings, and the speech token for one
//! stream of a meeting.
//!
//! Each path is named once here. The bodies are typed. JSON is camelCase, enums are snake_case, and times are RFC 3339
//! strings. An optional time is `null`.
//!
//! The rules a client follows:
//!
//! - Show meetings only when [`STATUS`] answers 200 with `enabled: true`. Any other answer means off.
//! - Every route mounts while the feature is off, and answers 503 `meetings_disabled`.
//! - Every error is `{"error": {"message", "type", "code"}}`. Branch on `code` ([`MeetingError`]).
//! - A create answers 201 for a new capture, and 200 with `created: false` when another member captures the event.
//! - A request body is at most [`MAX_BODY_BYTES`]; a field a body type does not name is refused.
//! - Post finished turns every [`TURNS_EVERY_SECONDS`], 1 to [`MAX_TURNS_PER_POST`] at a time. A post counts as a
//!   heartbeat. A turn's `seq` is the client's own number, from 0, across both channels; a resent turn is skipped.
//! - A meeting with no heartbeat for `heartbeatTimeoutSeconds` ends by itself, marked partial.
//! - 409 `meeting_not_recording` on a heartbeat or a post means the meeting no longer records: stop at once.
//! - Turns may still be posted after the end (a late flush).

use serde::{Deserialize, Serialize};

use crate::url::enc;

/// `GET`: whether meetings are on for the caller ([`MeetingsStatus`]).
pub const STATUS: &str = "/v1/meetings/status";
/// `POST`: start a capture ([`CreateMeeting`] → [`MeetingCreated`]).
pub const MEETINGS: &str = "/v1/meetings";

/// How often a capture posts its finished turns.
pub const TURNS_EVERY_SECONDS: u64 = 5;
/// The most turns one post carries.
pub const MAX_TURNS_PER_POST: usize = 200;
/// The largest request body the Gateway reads (413 `request_too_large` above it).
pub const MAX_BODY_BYTES: usize = 1_000_000;
/// The longest turn text, in characters.
pub const MAX_TURN_CHARS: usize = 10_000;
/// The longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// The most attendees a meeting lists.
pub const MAX_ATTENDEES: usize = 200;

/// `POST`: the capture is alive ([`MeetingHeartbeat`]).
pub fn heartbeat(id: &str) -> String {
    format!("{MEETINGS}/{}/heartbeat", enc(id))
}

/// `POST`: finished turns ([`AppendTurns`] → [`TurnsAppended`]).
pub fn turns(id: &str) -> String {
    format!("{MEETINGS}/{}/turns", enc(id))
}

/// `POST`: end the capture ([`EndMeeting`] → [`Meeting`]). A second end answers the meeting as it is.
pub fn end(id: &str) -> String {
    format!("{MEETINGS}/{}/end", enc(id))
}

/// `GET` and `PUT`: one series' settings ([`SeriesSettings`]). A series with none saved answers the defaults.
pub fn series(key: &str) -> String {
    format!("{MEETINGS}/series/{}", enc(key))
}

/// The error codes a meeting route answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeetingError {
    /// 503: the feature is off.
    Disabled,
    /// 403: the organization turned meetings off.
    PolicyOff,
    /// 400: a limit is broken.
    Invalid,
    /// 404: no such meeting for the caller.
    NotFound,
    /// 403: only the recorder may do this.
    RecorderOnly,
    /// 409: the caller already captures another meeting.
    CaptureOpen,
    /// 409: the meeting no longer records.
    NotRecording,
    /// 409: any other move the meeting's state forbids.
    StateConflict,
}

impl MeetingError {
    /// The error for Gateway's `code`, or none for a code this client does not act on.
    pub fn from_code(code: &str) -> Option<MeetingError> {
        Some(match code {
            "meetings_disabled" => MeetingError::Disabled,
            "meetings_policy_off" => MeetingError::PolicyOff,
            "meeting_invalid" => MeetingError::Invalid,
            "meeting_not_found" => MeetingError::NotFound,
            "meeting_recorder_only" => MeetingError::RecorderOnly,
            "meeting_capture_open" => MeetingError::CaptureOpen,
            "meeting_not_recording" => MeetingError::NotRecording,
            "meeting_state_conflict" => MeetingError::StateConflict,
            _ => return None,
        })
    }

    /// Gateway's `code` for this error.
    pub fn code(self) -> &'static str {
        match self {
            MeetingError::Disabled => "meetings_disabled",
            MeetingError::PolicyOff => "meetings_policy_off",
            MeetingError::Invalid => "meeting_invalid",
            MeetingError::NotFound => "meeting_not_found",
            MeetingError::RecorderOnly => "meeting_recorder_only",
            MeetingError::CaptureOpen => "meeting_capture_open",
            MeetingError::NotRecording => "meeting_not_recording",
            MeetingError::StateConflict => "meeting_state_conflict",
        }
    }

    /// The HTTP status Gateway sends with this error.
    pub fn status(self) -> u16 {
        match self {
            MeetingError::Disabled => 503,
            MeetingError::PolicyOff | MeetingError::RecorderOnly => 403,
            MeetingError::Invalid => 400,
            MeetingError::NotFound => 404,
            MeetingError::CaptureOpen | MeetingError::NotRecording | MeetingError::StateConflict => 409,
        }
    }
}

/// `GET /v1/meetings/status`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingsStatus {
    pub enabled: bool,
    /// The organization wants a meeting with attendees outside it to ask first.
    #[serde(default)]
    pub ask_before_externals: bool,
    pub max_seconds: u64,
    pub heartbeat_timeout_seconds: u64,
    /// The meeting the caller captures now, by the Gateway's records.
    #[serde(default)]
    pub recording: Option<String>,
}

/// The calendar event a meeting captures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    /// The connector the event came from, such as `google-calendar`.
    pub connector: String,
    pub event_id: String,
    /// What every meeting of one recurring series shares.
    pub series_key: Option<String>,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub meeting_url: Option<String>,
}

/// One invitee, as a create names them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAttendee {
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organizer: Option<bool>,
}

/// Where a meeting's transcript comes from. A desktop capture is always `desktop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Desktop,
    GoogleMeet,
    Zoom,
}

/// `POST /v1/meetings`. Only `title` is required.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMeeting {
    pub title: String,
    pub source: Source,
    pub calendar: Option<CalendarEvent>,
    pub attendees: Vec<NewAttendee>,
    /// Left `null` by a desktop capture: the Gateway starts the clock.
    pub started_at: Option<String>,
}

/// A meeting's state on the Gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingState {
    Recording,
    Ended,
    Summarizing,
    Ready,
    Delivered,
    Failed,
    Discarded,
}

/// Why a meeting ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// The recorder stopped it.
    Stopped,
    /// The event ended and nobody spoke for a while.
    Silence,
    /// It reached the longest capture.
    MaxLength,
    /// A platform transcript, read after the event.
    Transcript,
    /// The Gateway heard no heartbeat in time.
    NoHeartbeat,
}

/// Who records a meeting. The Gateway may not know their name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorder {
    pub user_id: String,
    pub name: Option<String>,
}

/// A meeting, with the fields a capturing client reads. Gateway sends more; they are ignored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub state: MeetingState,
    pub recorder: Recorder,
    /// The caller is the recorder.
    pub mine: bool,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub end_reason: Option<EndReason>,
    #[serde(default)]
    pub partial: bool,
}

/// `POST /v1/meetings`: the meeting, and whether this call created it. `created: false` means another member already
/// captures the same event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingCreated {
    #[serde(flatten)]
    pub meeting: Meeting,
    pub created: bool,
}

/// `POST /v1/meetings/{id}/heartbeat`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingHeartbeat {
    pub state: MeetingState,
    pub heartbeat_at: String,
    /// When the Gateway ends the meeting if no heartbeat comes before.
    pub ends_if_silent_at: String,
    /// When the meeting reaches the longest capture.
    pub ends_by: String,
}

/// Which stream a turn was heard on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// The microphone: the recorder and anyone in the room with them.
    Mic,
    /// What the Mac plays: the other people in the call.
    System,
}

/// One finished turn, as text. `start_ms` and `end_ms` count from the meeting's start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub seq: u64,
    pub channel: Channel,
    /// The speech service's label for the voice, such as `A`.
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// `POST /v1/meetings/{id}/turns`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendTurns {
    pub turns: Vec<Turn>,
}

/// The answer to [`AppendTurns`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnsAppended {
    /// How many turns were new. A resent turn is not counted.
    pub written: u64,
    pub state: MeetingState,
}

/// Why the client ends a capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    Stopped,
    Silence,
    MaxLength,
}

/// `POST /v1/meetings/{id}/end`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndMeeting {
    pub reason: StopReason,
}

/// `GET /v1/meetings/series/{seriesKey}`: one recurring series' settings, or the defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesSettings {
    pub series_key: String,
    pub title: Option<String>,
    /// The capture starts by itself at the event's start.
    pub auto_start: bool,
    pub send_to_members: bool,
    #[serde(default)]
    pub always_send_to: Vec<String>,
    pub slack_channel: Option<String>,
    #[serde(default)]
    pub pre_meeting_notice: bool,
    pub updated_at: Option<String>,
}

impl SeriesSettings {
    /// The settings of a series nobody set up.
    pub fn defaults(series_key: &str) -> SeriesSettings {
        SeriesSettings {
            series_key: series_key.into(),
            title: None,
            auto_start: false,
            send_to_members: true,
            always_send_to: Vec::new(),
            slack_channel: None,
            pre_meeting_notice: false,
            updated_at: None,
        }
    }
}

/// The body of `POST /v1/chat/voice-token` for one stream of a meeting. A meeting token labels speakers and lasts
/// longer than dictation's; the client opens a new one when a session ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingVoiceToken {
    /// Always `meeting`.
    pub purpose: String,
    pub channel: Channel,
    pub meeting_id: String,
}

impl MeetingVoiceToken {
    pub fn new(meeting_id: &str, channel: Channel) -> MeetingVoiceToken {
        MeetingVoiceToken {
            purpose: "meeting".into(),
            channel,
            meeting_id: meeting_id.into(),
        }
    }
}

#[cfg(test)]
#[path = "meetings_tests.rs"]
mod tests;
