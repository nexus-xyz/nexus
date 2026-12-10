//! What a capture asks of the Gateway, behind a trait. [`Gateway`] holds every path, body and answer; it sends them
//! through a [`Transport`]: the app's signed-in client in the app, the fake Gateway in tests (`fake.rs`), which answers
//! in the Gateway's statuses and error envelope (`{"error": {"message", "type", "code"}}`). So the tests run the same
//! requests and the same reading of each answer as the app.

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

/// The HTTP methods the meeting calls use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// Sends one call: a 2xx answer's JSON body (`{}` when empty), or the Gateway's error with its status and `code`.
pub trait Transport: Send + Sync + 'static {
    fn send(&self, method: Method, path: String, body: Value)
    -> BoxFuture<'static, Result<Value, nexus_client::Error>>;
}

impl Transport for nexus_client::Client {
    fn send(
        &self,
        method: Method,
        path: String,
        body: Value,
    ) -> BoxFuture<'static, Result<Value, nexus_client::Error>> {
        let client = self.clone();
        Box::pin(async move {
            match method {
                Method::Get => client.get(&path).await,
                Method::Post => client.post(&path, body).await,
            }
        })
    }
}

/// The Gateway's meeting routes over a [`Transport`].
#[derive(Clone)]
pub struct Gateway {
    transport: Arc<dyn Transport>,
}

impl Gateway {
    /// Through the app's signed-in client.
    pub fn shared(client: nexus_client::Client) -> Arc<dyn MeetingsApi> {
        Gateway::over(Arc::new(client))
    }

    pub fn over(transport: Arc<dyn Transport>) -> Arc<dyn MeetingsApi> {
        Arc::new(Gateway { transport })
    }

    fn call<T: DeserializeOwned + Send + 'static>(&self, method: Method, path: String, body: Value) -> Answer<T> {
        let sent = self.transport.send(method, path, body);
        Box::pin(async move { typed(sent.await) })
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
        self.call(Method::Get, meetings::STATUS.into(), Value::Null)
    }

    /// 201 with `created: true` for a new capture, 200 with `created: false` when another member captures the event.
    fn create(&self, create: CreateMeeting) -> Answer<MeetingCreated> {
        self.call(Method::Post, meetings::MEETINGS.into(), body(create))
    }

    /// The route takes no body; `{}` reads as none.
    fn heartbeat(&self, id: &str) -> Answer<MeetingHeartbeat> {
        self.call(Method::Post, meetings::heartbeat(id), json!({}))
    }

    fn turns(&self, id: &str, turns: Vec<Turn>) -> Answer<TurnsAppended> {
        self.call(Method::Post, meetings::turns(id), body(AppendTurns { turns }))
    }

    fn end(&self, id: &str, reason: StopReason) -> Answer<Meeting> {
        self.call(Method::Post, meetings::end(id), body(EndMeeting { reason }))
    }

    fn series(&self, key: &str) -> Answer<SeriesSettings> {
        self.call(Method::Get, meetings::series(key), Value::Null)
    }

    fn voice_socket(&self, id: &str, channel: Channel) -> Answer<String> {
        let ask = body(MeetingVoiceToken::new(id, channel));
        let sent = self
            .transport
            .send(Method::Post, nexus_client::chat::VOICE_SOCKET.into(), ask);
        Box::pin(async move {
            let token = sent.await.map_err(error)?;
            token
                .get("url")
                .and_then(Value::as_str)
                .map(String::from)
                .ok_or(ApiError::Network)
        })
    }

    fn calendar_events(&self, ask: Value) -> Answer<Value> {
        let path = nexus_client::connectors::GOOGLE_CALENDAR_EVENTS_READ.into();
        let sent = self.transport.send(Method::Post, path, ask);
        Box::pin(async move { sent.await.map_err(error) })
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
