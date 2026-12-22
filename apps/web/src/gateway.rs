//! Gateway from the browser: `nexus-client-core`'s calls over the browser's `fetch` ([`Fetch`]). The page's own origin
//! answers every call: nexus.inc rewrites `/v1/...` to Gateway and mints the person's token at `POST /app/api/session`
//! from their nexus.inc sign-in. Gateway sends no CORS headers, so the app must be served from that origin (README.md).
//!
//! Paths, answer types, errors and the chat stream are Desktop's own (`nexus_client_core::chat`). Only the transport
//! and nexus.inc's session are here.

use nexus_client_core::Error;
pub use nexus_client_core::account::Account;
pub use nexus_client_core::chat::{ChatDetail, ChatMessage as Message, ChatSummary};
use serde::Deserialize;

/// `x-nexus-client`, as Desktop sends `desktop/<version>`.
pub const CLIENT: &str = concat!("web-gpui/", env!("CARGO_PKG_VERSION"));

/// Who is signed in, from `POST /app/api/session`.
#[derive(Debug, Clone, Deserialize)]
pub struct Session {
    pub token: String,
    pub tenant: Tenant,
    /// Who this is, once Gateway has said (`GET /v1/tenants/me`).
    #[serde(skip)]
    pub account: Option<Account>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tenant {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: Option<String>,
}

/// Why a call failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// No nexus.inc sign-in on this origin (or no session route: the app is not served by nexus.inc).
    SignedOut,
    /// Signed in, but the organization in the address is not one of the person's (nexus.inc's `not_a_member`).
    NoAccess,
    /// A new person Gateway lets in only with an invitation (nexus.inc's `invite_required`).
    InviteRequired,
    /// No chat with that id: deleted, or a wrong link.
    Missing,
    /// The connection broke while an answer streamed in. The part that came stays.
    Dropped,
    /// Anything else, as a sentence.
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::SignedOut => f.write_str("Not signed in"),
            Failure::NoAccess => f.write_str("Not a member of this organization"),
            Failure::InviteRequired => f.write_str("An invitation is needed"),
            Failure::Missing => f.write_str("No chat with that id"),
            Failure::Dropped => f.write_str("The answer stopped before its end"),
            Failure::Other(message) => f.write_str(message),
        }
    }
}

impl From<Error> for Failure {
    /// Gateway's 401 is a lapsed sign-in; anything else is said as `nexus-client-core` words it.
    fn from(error: Error) -> Failure {
        match &error {
            Error::Core(core) if core.status == 401 => Failure::SignedOut,
            Error::Core(core) => Failure::Other(core.rate_limited_message().unwrap_or_else(|| error.to_string())),
            Error::Transport(_) => Failure::Other(error.to_string()),
        }
    }
}

/// Whether nexus.inc's session route answered as a signed-out visitor, or is not there: a static host without
/// nexus.inc's routes answers 404 or 405 (or its HTML page); a signed-out visitor 401, 403 or a redirect to sign-in.
pub fn signed_out(status: u16, content_type: Option<&str>) -> bool {
    content_type.is_some_and(|kind| kind.contains("text/html")) || matches!(status, 401 | 403 | 404 | 405 | 501)
}

/// What a refused session answer means, from its status, content type and body. None: it did not refuse.
///
/// nexus.inc's session route says why it refused a signed-in person in `error.code`: `not_a_member` (the address
/// names someone else's organization), `invite_required` (a new person without an invitation). Every other refusal,
/// and a host that has no session route, reads as signed out.
pub fn session_refusal(status: u16, content_type: Option<&str>, body: &[u8]) -> Option<Failure> {
    if (200..300).contains(&status) && !content_type.is_some_and(|kind| kind.contains("text/html")) {
        return None;
    }
    if status == 403 {
        #[derive(Deserialize)]
        struct Answer {
            error: Code,
        }
        #[derive(Deserialize)]
        struct Code {
            code: Option<String>,
        }
        let code = serde_json::from_slice::<Answer>(body)
            .ok()
            .and_then(|answer| answer.error.code);
        return Some(match code.as_deref() {
            Some("not_a_member") => Failure::NoAccess,
            Some("invite_required") => Failure::InviteRequired,
            _ => Failure::SignedOut,
        });
    }
    if signed_out(status, content_type) {
        return Some(Failure::SignedOut);
    }
    Some(session_failure(status, body))
}

/// Reads [`nexus_client_core::CoreError`]'s message for a failed session answer.
fn session_failure(status: u16, body: &[u8]) -> Failure {
    let error: nexus_client_core::CoreError =
        nexus_client_core::error::failed_answer(status, &String::from_utf8_lossy(body));
    Failure::from(Error::from(error))
}

/// A failed chat read: 404 is a chat that is not there; anything else as [`Failure::from`] words it.
pub fn chat_failure(error: Error) -> Failure {
    match &error {
        Error::Core(core) if core.status == 404 => Failure::Missing,
        _ => error.into(),
    }
}

#[cfg(target_family = "wasm")]
pub use browser::*;

#[cfg(target_family = "wasm")]
mod browser {
    use std::pin::Pin;

    use futures::Stream;
    use js_sys::{Reflect, Uint8Array};
    use nexus_client_core::http::Bytes;
    use nexus_client_core::{Exchange, Http, Method, Result, Streamed, Transport, chat};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, ReadableStreamDefaultReader, Request, RequestCredentials, RequestInit, Response};

    use super::*;

    fn js_error(value: JsValue) -> Error {
        let text = value
            .as_string()
            .or_else(|| {
                value
                    .dyn_ref::<js_sys::Error>()
                    .map(|error| String::from(error.message()))
            })
            .unwrap_or_else(|| format!("{value:?}"));
        // `fetch` rejects only when no answer came: offline, a refused connection, a blocked request.
        Error::Transport(Transport::Unreachable(text))
    }

    /// Gateway through this page's origin with `fetch`, signed in with the person's token when there is one.
    #[derive(Debug, Clone, Default)]
    pub struct Fetch {
        pub token: Option<String>,
    }

    impl Fetch {
        pub fn signed_in(token: &str) -> Fetch {
            Fetch {
                token: Some(token.to_string()),
            }
        }

        async fn send(
            &self,
            method: Method,
            path: &str,
            extra: &[(String, String)],
            body: Option<Bytes>,
        ) -> Result<Response> {
            let headers = Headers::new().map_err(js_error)?;
            headers.set("x-nexus-client", CLIENT).map_err(js_error)?;
            if let Some(token) = &self.token {
                headers
                    .set("authorization", &format!("Bearer {token}"))
                    .map_err(js_error)?;
            }
            for (name, value) in extra {
                headers.set(name, value).map_err(js_error)?;
            }
            let init = RequestInit::new();
            init.set_method(method.as_str());
            init.set_credentials(RequestCredentials::SameOrigin);
            if let Some(body) = body {
                if !extra.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
                    headers.set("content-type", "application/json").map_err(js_error)?;
                }
                init.set_body(&Uint8Array::from(body.as_ref()));
            }
            init.set_headers(&headers);
            let request = Request::new_with_str_and_init(path, &init).map_err(js_error)?;
            let window = web_sys::window().ok_or_else(|| Error::Transport(Transport::Other("no window".into())))?;
            let response = JsFuture::from(window.fetch_with_request(&request))
                .await
                .map_err(js_error)?;
            response.dyn_into::<Response>().map_err(js_error)
        }
    }

    fn header_pairs(response: &Response) -> Vec<(String, String)> {
        ["content-type", "retry-after"]
            .into_iter()
            .filter_map(|name| Some((name.to_string(), response.headers().get(name).ok()??)))
            .collect()
    }

    /// An answer's body as its bytes arrive.
    pub type Body = Pin<Box<dyn Stream<Item = Result<Bytes>>>>;

    impl Http for Fetch {
        type Body = Body;

        async fn exchange(
            &self,
            method: Method,
            path: &str,
            extra: &[(String, String)],
            body: Option<Bytes>,
        ) -> Result<Exchange> {
            let response = self.send(method, path, extra, body).await?;
            let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?)
                .await
                .map_err(js_error)?;
            Ok(Exchange {
                status: response.status(),
                headers: header_pairs(&response),
                body: Bytes::from(Uint8Array::new(&buffer).to_vec()),
            })
        }

        async fn stream(
            &self,
            method: Method,
            path: &str,
            extra: &[(String, String)],
            body: Option<Bytes>,
        ) -> Result<Streamed<Body>> {
            let response = self.send(method, path, extra, body).await?;
            let headers = header_pairs(&response);
            let reader = match response.body() {
                Some(body) => Some(
                    body.get_reader()
                        .dyn_into::<ReadableStreamDefaultReader>()
                        .map_err(|error| js_error(error.into()))?,
                ),
                None => None,
            };
            let chunks = futures::stream::unfold(reader, |reader| async move {
                let reader = reader?;
                let read = match JsFuture::from(reader.read()).await {
                    Ok(read) => read,
                    Err(error) => return Some((Err(js_error(error)), None)),
                };
                let done = Reflect::get(&read, &JsValue::from_str("done"))
                    .ok()
                    .and_then(|done| done.as_bool())
                    .unwrap_or(true);
                if done {
                    return None;
                }
                let value = Reflect::get(&read, &JsValue::from_str("value")).ok()?;
                Some((Ok(Bytes::from(Uint8Array::new(&value).to_vec())), Some(reader)))
            });
            Ok(Streamed {
                status: response.status(),
                headers,
                body: Box::pin(chunks),
            })
        }
    }

    /// The signed-in person's Gateway token from nexus.inc's session route (`route::Links::session`). `org` is the
    /// organization to open (its slug), else nexus.inc's choice.
    pub async fn sign_in(session: &str, org: Option<&str>) -> std::result::Result<Session, Failure> {
        let body = match org {
            Some(org) => serde_json::json!({ "org": org }),
            None => serde_json::json!({}),
        };
        let body = Bytes::from(body.to_string());
        let answer = Fetch::default()
            .exchange(
                Method::POST,
                session,
                &[("accept".into(), "application/json".into())],
                Some(body),
            )
            .await?;
        let kind = answer
            .headers
            .iter()
            .find(|(name, _)| name == "content-type")
            .map(|(_, kind)| kind.as_str());
        if let Some(refusal) = session_refusal(answer.status, kind, &answer.body) {
            return Err(refusal);
        }
        serde_json::from_slice(&answer.body).map_err(|error| Failure::Other(format!("unreadable answer ({error})")))
    }

    /// Who `token` is signed in as.
    pub async fn account(token: &str) -> std::result::Result<Account, Failure> {
        Ok(nexus_client_core::account::read(&Fetch::signed_in(token)).await?)
    }

    pub async fn chats(token: &str) -> std::result::Result<Vec<ChatSummary>, Failure> {
        Ok(chat::chats(&Fetch::signed_in(token)).await?)
    }

    pub async fn chat(token: &str, id: &str) -> std::result::Result<ChatDetail, Failure> {
        chat::open(&Fetch::signed_in(token), id).await.map_err(chat_failure)
    }

    pub async fn new_chat(token: &str) -> std::result::Result<ChatSummary, Failure> {
        Ok(chat::start(&Fetch::signed_in(token)).await?)
    }

    /// Send `content` to chat `id`. `on_chunk` gets each event of the answer as it streams
    /// (`nexus_client_core::sse::delta` reads its text); the end is the stored question and answer.
    pub async fn send_message(
        token: &str,
        id: &str,
        content: &str,
        on_chunk: impl FnMut(&serde_json::Value),
    ) -> std::result::Result<nexus_client_core::ChatOutcome, Failure> {
        let body = serde_json::json!({ "content": content });
        let mut on_chunk = on_chunk;
        let mut streaming = false;
        let sent = chat::send_message(&Fetch::signed_in(token), id, body, None, |chunk| {
            streaming = true;
            on_chunk(chunk);
        })
        .await;
        // The shared reader stops at a broken stream's first error (a broken stream may never end).
        sent.map_err(|error| match error {
            Error::Transport(_) if streaming => Failure::Dropped,
            error => error.into(),
        })
    }

    /// The query parameter `name` of this page's address.
    pub fn query(name: &str) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search)
            .ok()?
            .get(name)
            .filter(|value| !value.is_empty())
    }

    /// Opens `target`, a nexus.inc page (`route::Links`), with a full page load.
    pub fn go(target: &str) {
        if let Some(window) = web_sys::window() {
            let _ = window.location().assign(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lapsed_sign_in_is_signed_out_and_other_errors_are_sentences() {
        let error =
            |status, body: &str| Failure::from(Error::from(nexus_client_core::error::failed_answer(status, body)));
        assert_eq!(error(401, r#"{"error":{"message":"expired"}}"#), Failure::SignedOut);
        assert_eq!(
            error(402, r#"{"error":{"message":"Budget reached"}}"#),
            Failure::Other("Budget reached".into())
        );
    }

    #[test]
    fn a_refused_session_says_why() {
        let refusal = |status, body: &str| session_refusal(status, Some("application/json"), body.as_bytes());
        assert_eq!(refusal(200, r#"{"token":"t"}"#), None);
        assert_eq!(
            refusal(
                403,
                r#"{"error":{"message":"You are not a member of beta","code":"not_a_member"}}"#
            ),
            Some(Failure::NoAccess)
        );
        assert_eq!(
            refusal(403, r#"{"error":{"message":"invite","code":"invite_required"}}"#),
            Some(Failure::InviteRequired)
        );
        assert_eq!(
            refusal(403, r#"{"error":{"message":"no","code":"sign_in_refused"}}"#),
            Some(Failure::SignedOut)
        );
        assert_eq!(refusal(403, "not json"), Some(Failure::SignedOut));
        assert_eq!(refusal(401, "{}"), Some(Failure::SignedOut));
        // The bundle's own host answers its HTML page, or nothing.
        assert_eq!(
            session_refusal(200, Some("text/html"), b"<!doctype html>"),
            Some(Failure::SignedOut)
        );
        assert_eq!(session_refusal(404, None, b""), Some(Failure::SignedOut));
        assert_eq!(
            refusal(502, r#"{"error":{"message":"Gateway is down"}}"#),
            Some(Failure::Other("Gateway is down".into()))
        );
    }

    #[test]
    fn a_chat_that_is_not_there_is_missing() {
        let error =
            |status, body: &str| chat_failure(Error::from(nexus_client_core::error::failed_answer(status, body)));
        assert_eq!(
            error(404, r#"{"error":{"message":"no chat session with that id"}}"#),
            Failure::Missing
        );
        assert_eq!(error(401, r#"{"error":{"message":"expired"}}"#), Failure::SignedOut);
    }

    #[test]
    fn a_static_host_or_a_signed_out_visitor_is_signed_out() {
        assert!(signed_out(404, None));
        assert!(signed_out(200, Some("text/html; charset=utf-8")));
        assert!(!signed_out(200, Some("application/json")));
        assert!(!signed_out(500, Some("application/json")));
    }
}
