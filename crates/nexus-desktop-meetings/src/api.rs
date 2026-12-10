//! What a capture asks of the Gateway, behind a trait: the app's signed-in client in the app ([`Gateway`]), the fake
//! Gateway in tests (`fake.rs`).

use std::sync::Arc;

use futures::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use nexus_client::meetings::{
    self, AppendTurns, Channel, CreateMeeting, EndMeeting, Meeting, MeetingCreated, MeetingError, MeetingHeartbeat,
    MeetingVoiceToken, MeetingsStatus, SeriesSettings, StopReason, Turn, TurnsAppended,
};

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// One of the meeting routes' own errors.
    Meeting(MeetingError),
    /// Another error status, such as 401 or 503 without a meeting code.
    Status(u16),
    /// The Gateway was not reached, or its answer did not read.
    Network,
}

impl ApiError {
    pub fn is(&self, error: MeetingError) -> bool {
        *self == ApiError::Meeting(error)
    }
}

pub type Answer<T> = BoxFuture<'static, Result<T, ApiError>>;

/// The Gateway's meeting routes, the meeting speech token and the calendar read.
pub trait MeetingsApi: Send + Sync + 'static {
    fn status(&self) -> Answer<MeetingsStatus>;
    fn create(&self, body: CreateMeeting) -> Answer<MeetingCreated>;
    fn heartbeat(&self, id: &str) -> Answer<MeetingHeartbeat>;
    fn turns(&self, id: &str, turns: Vec<Turn>) -> Answer<TurnsAppended>;
    fn end(&self, id: &str, reason: StopReason) -> Answer<Meeting>;
    fn series(&self, key: &str) -> Answer<SeriesSettings>;
    /// The speech socket's address for one stream of a meeting, from a new token.
    fn voice_socket(&self, id: &str, channel: Channel) -> Answer<String>;
    /// The calendar connector's events for `body` (`calendar::request`).
    fn calendar_events(&self, body: Value) -> Answer<Value>;
}

/// The Gateway through the app's signed-in client.
#[derive(Clone)]
pub struct Gateway {
    client: nexus_client::Client,
}

impl Gateway {
    pub fn shared(client: nexus_client::Client) -> Arc<dyn MeetingsApi> {
        Arc::new(Gateway { client })
    }
}

fn error(error: nexus_client::Error) -> ApiError {
    match error {
        nexus_client::Error::Core(core) => core
            .code
            .as_deref()
            .and_then(MeetingError::from_code)
            .map(ApiError::Meeting)
            .unwrap_or(ApiError::Status(core.status)),
        nexus_client::Error::Transport(_) => ApiError::Network,
    }
}

fn typed<T: DeserializeOwned>(answer: Result<Value, nexus_client::Error>) -> Result<T, ApiError> {
    serde_json::from_value(answer.map_err(error)?).map_err(|_| ApiError::Network)
}

fn body(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

impl MeetingsApi for Gateway {
    fn status(&self) -> Answer<MeetingsStatus> {
        let client = self.client.clone();
        Box::pin(async move { typed(client.get(meetings::STATUS).await) })
    }

    fn create(&self, create: CreateMeeting) -> Answer<MeetingCreated> {
        let client = self.client.clone();
        Box::pin(async move { typed(client.post(meetings::MEETINGS, body(create)).await) })
    }

    fn heartbeat(&self, id: &str) -> Answer<MeetingHeartbeat> {
        let (client, path) = (self.client.clone(), meetings::heartbeat(id));
        Box::pin(async move { typed(client.post(&path, json!({})).await) })
    }

    fn turns(&self, id: &str, turns: Vec<Turn>) -> Answer<TurnsAppended> {
        let (client, path) = (self.client.clone(), meetings::turns(id));
        Box::pin(async move { typed(client.post(&path, body(AppendTurns { turns })).await) })
    }

    fn end(&self, id: &str, reason: StopReason) -> Answer<Meeting> {
        let (client, path) = (self.client.clone(), meetings::end(id));
        Box::pin(async move { typed(client.post(&path, body(EndMeeting { reason })).await) })
    }

    fn series(&self, key: &str) -> Answer<SeriesSettings> {
        let (client, path) = (self.client.clone(), meetings::series(key));
        Box::pin(async move { typed(client.get(&path).await) })
    }

    fn voice_socket(&self, id: &str, channel: Channel) -> Answer<String> {
        let client = self.client.clone();
        let ask = body(MeetingVoiceToken::new(id, channel));
        Box::pin(async move {
            let token = client
                .post(nexus_client::chat::VOICE_SOCKET, ask)
                .await
                .map_err(error)?;
            token
                .get("url")
                .and_then(Value::as_str)
                .map(String::from)
                .ok_or(ApiError::Network)
        })
    }

    fn calendar_events(&self, ask: Value) -> Answer<Value> {
        let client = self.client.clone();
        Box::pin(async move {
            client
                .post(nexus_client::connectors::GOOGLE_CALENDAR_EVENTS_READ, ask)
                .await
                .map_err(error)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gateway_errors_read_as_meeting_errors_by_their_code() {
        let core = |status, code: Option<&str>| {
            nexus_client::Error::from(nexus_client::CoreError {
                status,
                message: String::new(),
                code: code.map(String::from),
                interval: None,
                details: None,
            })
        };
        assert_eq!(
            error(core(409, Some("meeting_not_recording"))),
            ApiError::Meeting(MeetingError::NotRecording)
        );
        assert_eq!(
            error(core(503, Some("meetings_disabled"))),
            ApiError::Meeting(MeetingError::Disabled)
        );
        assert_eq!(error(core(401, Some("unauthorized"))), ApiError::Status(401));
        assert_eq!(error(core(500, None)), ApiError::Status(500));
    }
}
