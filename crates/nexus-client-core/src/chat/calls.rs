//! The chat calls every client makes, typed, on any transport: the sidebar's list, one chat, a new chat, and a message
//! with its streamed answer.

use futures::StreamExt;
use serde::Deserialize;
use serde_json::Value;

use super::{RECENT, SESSIONS, messages, session};
use crate::error::{Result, Transport, failed_answer};
use crate::http::{Bytes, Http, Method, call, is_event_stream, retry_after};
use crate::sse::{ChatOutcome, ChatStream, Decoder};

/// One chat as a list shows it. Fields Gateway leaves out read as empty.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub updated_at: String,
}

/// `GET` [`RECENT`]'s answer.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatList {
    pub sessions: Vec<ChatSummary>,
}

/// One stored message of a chat: who said it (`user`, `assistant`) and its text.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    #[serde(default)]
    pub content: String,
}

/// `GET` [`session`]'s answer: the chat and its messages.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatDetail {
    #[serde(flatten)]
    pub summary: ChatSummary,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
}

fn typed<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| Transport::Other(format!("Nexus Gateway sent an unreadable answer ({error})")).into())
}

/// The first 50 chats, newest first, without the archived ones.
pub async fn chats<H: Http>(http: &H) -> Result<Vec<ChatSummary>> {
    let list: ChatList = typed(call(http, Method::GET, RECENT, None).await?)?;
    Ok(list.sessions)
}

/// One chat with its messages.
pub async fn open<H: Http>(http: &H, id: &str) -> Result<ChatDetail> {
    typed(call(http, Method::GET, &session(id), None).await?)
}

/// A new, empty chat.
pub async fn start<H: Http>(http: &H) -> Result<ChatSummary> {
    typed(call(http, Method::POST, SESSIONS, Some(Value::Object(Default::default()))).await?)
}

/// Post a chat message and read the answer as it streams. `on_chunk` gets every event as it arrives (the first carries
/// the stored question, the deltas the text, the last the stored answer). A refusal (403, 402) or a failure mid-way is
/// Gateway's error, with `details` naming the session and the stored message. `key` is the send's own
/// `Idempotency-Key`, kept by a caller that sends it again; None lets the transport choose. A busy model's refusal
/// (429, 529) carries its `Retry-After` in seconds as `interval`.
pub async fn send_message<H: Http>(
    http: &H,
    id: &str,
    body: Value,
    key: Option<&str>,
    mut on_chunk: impl FnMut(&Value),
) -> Result<ChatOutcome> {
    let mut body = body;
    if let Value::Object(map) = &mut body {
        map.insert("stream".into(), Value::Bool(true));
    }
    let bytes = Bytes::from(serde_json::to_vec(&body).unwrap_or_default());
    let mut extra = vec![("accept".to_string(), "text/event-stream".to_string())];
    if let Some(key) = key {
        extra.push(("idempotency-key".to_string(), key.to_string()));
    }
    let mut answer = http.stream(Method::POST, &messages(id), &extra, Some(bytes)).await?;
    if !(200..300).contains(&answer.status) || !is_event_stream(&answer.headers) {
        let mut text = Vec::new();
        while let Some(chunk) = answer.body.next().await {
            text.extend_from_slice(&chunk?);
        }
        let mut error = failed_answer(answer.status, &String::from_utf8_lossy(&text));
        error.interval = matches!(answer.status, 429 | 529)
            .then(|| retry_after(&answer.headers)?.trim().parse::<u64>().ok())
            .flatten()
            .map(|seconds| seconds as f64);
        return Err(error.into());
    }
    let mut decoder = Decoder::new();
    let mut outcome = ChatStream::new();
    while let Some(chunk) = answer.body.next().await {
        for event in decoder.push(&chunk?) {
            let event = event?;
            outcome.observe(&event);
            on_chunk(&event);
        }
    }
    outcome.finish()
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
