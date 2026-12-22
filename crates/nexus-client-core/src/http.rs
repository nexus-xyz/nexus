//! The transport, as a trait: how a client sends one request to Gateway and reads its answer. `nexus-client` sends with
//! reqwest on tokio (its retries, rate-limit hold and `If-Match` included); the browser app sends with `fetch`. The
//! typed calls in this crate ([`call`], [`crate::chat`]) are written once, against [`Http`].
//!
//! The futures are not `Send`: the browser has one thread. A native transport's futures still are, and a caller that
//! names its concrete transport keeps that.

use std::future::Future;

pub use bytes::Bytes;
use futures::Stream;
pub use http::Method;
use serde_json::Value;

use crate::error::{Result, Transport, failed_answer_after, parse_answer};

/// A raw answer, for a caller that reads Gateway's answer itself (its status, headers and bytes) instead of as JSON.
#[derive(Debug, Clone)]
pub struct Exchange {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

/// An answer whose body is still arriving (server-sent events, a download).
pub struct Streamed<B> {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: B,
}

/// Sends requests to Gateway. `path` starts with `/v1/` and is relative to the transport's Gateway; `extra` are this
/// call's headers on top of the transport's own (its sign-in, its client name). A body is JSON unless `extra` names
/// another `content-type`. Gateway's error statuses are answers, not errors: only a request that got no answer fails.
pub trait Http {
    /// A streamed answer's body, chunk by chunk.
    type Body: Stream<Item = Result<Bytes>> + Unpin;

    /// One request, its whole answer read.
    fn exchange(
        &self,
        method: Method,
        path: &str,
        extra: &[(String, String)],
        body: Option<Bytes>,
    ) -> impl Future<Output = Result<Exchange>>;

    /// One request, its answer's body read as it arrives.
    fn stream(
        &self,
        method: Method,
        path: &str,
        extra: &[(String, String)],
        body: Option<Bytes>,
    ) -> impl Future<Output = Result<Streamed<Self::Body>>>;
}

/// A JSON call: Gateway's answer, or its error as `Error::Core` (with a 429's or a paused sign-in's `Retry-After`).
pub async fn call<H: Http>(http: &H, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
    let body = body.map(|body| Bytes::from(serde_json::to_vec(&body).unwrap_or_default()));
    let exchange = http.exchange(method, path, &[], body).await?;
    let text = String::from_utf8_lossy(&exchange.body);
    if !(200..300).contains(&exchange.status) {
        return Err(failed_answer_after(exchange.status, &text, retry_after(&exchange.headers)).into());
    }
    parse_answer(exchange.status, &text, &[])
}

/// A JSON answer read as `T`.
pub(crate) fn typed<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| Transport::Other(format!("Nexus Gateway sent an unreadable answer ({error})")).into())
}

/// An answer's `Retry-After`, whatever the case of the header's name.
pub fn retry_after(headers: &[(String, String)]) -> Option<&str> {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
        .map(|(_, value)| value.as_str())
}

/// Whether an answer's `content-type` is server-sent events.
pub fn is_event_stream(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case("content-type") && value.contains("text/event-stream"))
}
