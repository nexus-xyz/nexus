//! What the app asks nexus.inc and Gateway with plain HTTP: a token for the signed-in person, who they are, and a new
//! chat. Everything else goes over the core protocol ([`crate::cloud`]).
//!
//! The page's own origin answers every call: nexus.inc rewrites `/v1/...` to Gateway and mints the person's token at
//! `POST /app/api/session` from their nexus.inc sign-in. Gateway sends no CORS headers, so the app must be served from
//! that origin (README.md). Paths, answer types and errors are Desktop's own (`nexus_client_core`).

use std::rc::Rc;

use futures::future::LocalBoxFuture;
pub use nexus_client_core::account::Account;
use nexus_client_core::http::Bytes;
use nexus_client_core::{Error, Exchange, Http, Method, Streamed, Transport};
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

/// Reads the person's accounts (`GET /v1/orgs`).
pub type ReadOrgs = Rc<dyn Fn() -> LocalBoxFuture<'static, Result<serde_json::Value, Failure>>>;

type Answer = LocalBoxFuture<'static, nexus_client_core::Result<Exchange>>;

/// Plain calls to Gateway as the signed-in person: the method, the path and a JSON body.
#[derive(Clone)]
pub struct Caller(Rc<dyn Fn(Method, String, Option<Bytes>) -> Answer>);

impl Caller {
    pub fn new(send: impl Fn(Method, String, Option<Bytes>) -> Answer + 'static) -> Caller {
        Caller(Rc::new(send))
    }
}

impl Http for Caller {
    type Body = futures::stream::Empty<nexus_client_core::Result<Bytes>>;

    async fn exchange(
        &self,
        method: Method,
        path: &str,
        _: &[(String, String)],
        body: Option<Bytes>,
    ) -> nexus_client_core::Result<Exchange> {
        (self.0)(method, path.to_string(), body).await
    }

    /// Text that streams comes over the core protocol, so nothing reads a body as it arrives.
    async fn stream(
        &self,
        _: Method,
        _: &str,
        _: &[(String, String)],
        _: Option<Bytes>,
    ) -> nexus_client_core::Result<Streamed<Self::Body>> {
        Err(Error::Transport(Transport::Other("no streamed answers here".into())))
    }
}

/// Reads this UTC month's usage of the organization it is given (`nexus_client_core::usage`).
pub type ReadUsage = Rc<dyn Fn(String) -> LocalBoxFuture<'static, Result<nexus_client_core::usage::Month, Unread>>>;

/// Why there is no usage to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// The person may not see it.
    Denied,
    Failed,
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
    /// Anything else, as a sentence.
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::SignedOut => f.write_str("Not signed in"),
            Failure::NoAccess => f.write_str("Not a member of this organization"),
            Failure::InviteRequired => f.write_str("An invitation is needed"),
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

#[cfg(target_family = "wasm")]
pub use browser::*;

#[cfg(target_family = "wasm")]
mod browser {
    use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
    use js_sys::Uint8Array;
    use nexus_assistant::agent as rules;
    use nexus_assistant::pane::{Asks, Call, Chunk, Stream};
    use nexus_assistant::web;
    use nexus_client_core::http::{Bytes, call};
    use nexus_client_core::{Exchange, Http, Method, Result, Streamed, Transport, chat};
    use nexus_protocol_client::{BoxFuture, Tokens};
    use std::cell::RefCell;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestCredentials, RequestInit, Response};

    use crate::cloud::MakeChat;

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
            self.send_until(method, path, extra, body, None).await
        }

        /// [`Fetch::send`], which `signal` stops.
        async fn send_until(
            &self,
            method: Method,
            path: &str,
            extra: &[(String, String)],
            body: Option<Bytes>,
            signal: Option<&web_sys::AbortSignal>,
        ) -> Result<Response> {
            let headers = Headers::new().map_err(js_error)?;
            headers.set("x-nexus-client", CLIENT).map_err(js_error)?;
            if let Some(token) = &self.token {
                headers
                    .set("authorization", &format!("Bearer {token}"))
                    .map_err(js_error)?;
            }
            // Gateway refuses a write that carries no key of its own. A caller that may send one again gives its key.
            if method != Method::GET {
                headers
                    .set("idempotency-key", &uuid::Uuid::new_v4().to_string())
                    .map_err(js_error)?;
            }
            for (name, value) in extra {
                headers.set(name, value).map_err(js_error)?;
            }
            let init = RequestInit::new();
            init.set_method(method.as_str());
            init.set_signal(signal);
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

    impl Http for Fetch {
        type Body = futures::stream::Empty<Result<Bytes>>;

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

        /// Text that streams comes over the core protocol, so nothing reads a body as it arrives.
        async fn stream(
            &self,
            _: Method,
            _: &str,
            _: &[(String, String)],
            _: Option<Bytes>,
        ) -> Result<Streamed<Self::Body>> {
            Err(Error::Transport(Transport::Other("no streamed answers here".into())))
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

    /// The people of the person's organization, as Desktop's sidebar reads them.
    pub async fn people(token: &str) -> std::result::Result<Vec<nexus_desktop_values::presence::Member>, Failure> {
        let answer = call(&Fetch::signed_in(token), Method::GET, "/v1/presence", None).await?;
        serde_json::from_value::<nexus_desktop_values::presence::Snapshot>(answer)
            .map(|answer| answer.members)
            .map_err(|error| Failure::Other(format!("unreadable answer ({error})")))
    }

    /// Whether the organization of `token` lets its chats search the web.
    pub async fn web_search(token: &str) -> std::result::Result<bool, Failure> {
        let settings = nexus_client_core::org::settings(&Fetch::signed_in(token)).await?;
        Ok(nexus_client_core::org::web_search_offered(&settings))
    }

    /// What the person signed in with `token` can see that matches `query`.
    pub async fn search(
        token: &str,
        query: &str,
    ) -> std::result::Result<Vec<nexus_client_core::search::SearchHit>, Failure> {
        Ok(nexus_client_core::search::find(&Fetch::signed_in(token), query).await?)
    }

    /// The skills that a chat of the person signed in with `token` can use.
    pub async fn skills(token: &str) -> std::result::Result<Vec<nexus_client_core::skills::Skill>, Failure> {
        Ok(nexus_client_core::skills::read(&Fetch::signed_in(token)).await?)
    }

    /// Whether this page's Gateway has no core protocol. A browser does not say why a WebSocket did not open, so this asks
    /// with a plain GET. It goes to the page's own address, as every other request does, also when the socket is
    /// elsewhere: a browser hides what another address answers. A server that does not answer tells nothing.
    pub async fn lacks_protocol() -> bool {
        let answer = Fetch::default()
            .exchange(Method::GET, crate::route::CORE, &[], None)
            .await;
        answer.is_ok_and(|answer| crate::health::is_unsupported(answer.status, &answer.body))
    }

    /// The person's nexus.inc sign-in as the protocol client's tokens. It keeps the last token, and asks nexus.inc for
    /// a new one when the client says that the last one ended.
    #[derive(Clone)]
    pub struct SignIn(Rc<Inner>);

    struct Inner {
        route: String,
        org: RefCell<Option<String>>,
        token: RefCell<Option<String>>,
        told: UnboundedSender<std::result::Result<Session, Failure>>,
    }

    impl SignIn {
        /// `route`: nexus.inc's session route. The receiver hears each answer of it.
        pub fn new(
            route: &str,
            org: Option<String>,
        ) -> (SignIn, UnboundedReceiver<std::result::Result<Session, Failure>>) {
            let (told, answers) = unbounded();
            let inner = Inner {
                route: route.to_string(),
                org: RefCell::new(org),
                token: RefCell::default(),
                told,
            };
            (SignIn(Rc::new(inner)), answers)
        }

        async fn token(&self, fresh: bool) -> std::result::Result<String, Failure> {
            let kept = self.0.token.borrow().clone();
            if let Some(token) = kept.filter(|_| !fresh) {
                return Ok(token);
            }
            let org = self.0.org.borrow().clone();
            let answer = sign_in(&self.0.route, org.as_deref()).await;
            if let Ok(session) = &answer {
                *self.0.token.borrow_mut() = Some(session.token.clone());
                // The next token is for the same organization, whatever nexus.inc's choice is then.
                if let Some(slug) = &session.tenant.slug {
                    *self.0.org.borrow_mut() = Some(slug.clone());
                }
            }
            let _ = self.0.told.unbounded_send(answer.clone());
            answer.map(|session| session.token)
        }

        /// Reads the person's accounts, with a new token when the last one ended.
        pub fn read_orgs(&self) -> ReadOrgs {
            let sign_in = self.clone();
            Rc::new(move || {
                let sign_in = sign_in.clone();
                Box::pin(async move {
                    match orgs(&sign_in.token(false).await?).await {
                        Err(Failure::SignedOut) => orgs(&sign_in.token(true).await?).await,
                        read => read,
                    }
                })
            })
        }

        /// Plain calls to Gateway, with a new token when the last one ended.
        pub fn caller(&self) -> Caller {
            let sign_in = self.clone();
            Caller::new(move |method, path, body| {
                let sign_in = sign_in.clone();
                Box::pin(async move {
                    let refused = |failure: Failure| Error::Transport(Transport::Other(failure.to_string()));
                    let token = sign_in.token(false).await.map_err(refused)?;
                    let send = async |token: &str| {
                        let fetch = Fetch::signed_in(token);
                        fetch.exchange(method.clone(), &path, &[], body.clone()).await
                    };
                    let answer = send(&token).await?;
                    if answer.status != 401 {
                        return Ok(answer);
                    }
                    send(&sign_in.token(true).await.map_err(refused)?).await
                })
            })
        }

        /// Reads the organization's usage, with a new token when the last one ended.
        pub fn read_usage(&self) -> crate::gateway::ReadUsage {
            use nexus_client_core::usage;
            let sign_in = self.clone();
            Rc::new(move |org| {
                let sign_in = sign_in.clone();
                Box::pin(async move {
                    let now = js_sys::Date::new_0();
                    let (year, month, day) = (now.get_utc_full_year(), now.get_utc_month() + 1, now.get_utc_date());
                    let today = format!("{year:04}-{month:02}-{day:02}");
                    for fresh in [false, true] {
                        let token = sign_in.token(fresh).await.map_err(|_| Unread::Failed)?;
                        match usage::month(&Fetch::signed_in(&token), &org, &today).await {
                            Ok(month) => return Ok(month),
                            Err(usage::Failure::Denied) => return Err(Unread::Denied),
                            Err(usage::Failure::Gateway(error))
                                if Failure::from(error.clone()) == Failure::SignedOut => {}
                            Err(failure) => {
                                log::warn!("usage: {failure:?}");
                                return Err(Unread::Failed);
                            }
                        }
                    }
                    Err(Unread::Failed)
                })
            })
        }

        /// Makes a chat, with a new token when the last one ended.
        pub fn make_chat(&self) -> MakeChat {
            let sign_in = self.clone();
            Rc::new(move |model| {
                let sign_in = sign_in.clone();
                Box::pin(async move {
                    match new_chat(&sign_in.token(false).await?, model.as_deref()).await {
                        Err(Failure::SignedOut) => new_chat(&sign_in.token(true).await?, model.as_deref()).await,
                        made => made,
                    }
                })
            })
        }
    }

    impl SignIn {
        /// The same tokens for the Board's client (`channels.rs`).
        pub fn ask(&self) -> nexus_board_client::Shared<nexus_board_client::Ask> {
            let sign_in = self.clone();
            Rc::new(move |fresh| Tokens::token(&sign_in, fresh))
        }
    }

    impl Tokens for SignIn {
        fn token(&self, fresh: bool) -> BoxFuture<std::result::Result<String, String>> {
            let sign_in = self.clone();
            Box::pin(async move { sign_in.token(fresh).await.map_err(|failure| failure.to_string()) })
        }
    }

    /// The person's Assistant, which nexus.inc serves below `base` for each organization. The page's own sign-in goes
    /// with each call, and no token.
    pub fn assistant(base: &str) -> crate::assistant_place::Server {
        let base = base.to_string();
        Rc::new(move |org| {
            Rc::new(Assistant {
                base: base.clone(),
                org: org.to_string(),
            })
        })
    }

    struct Assistant {
        base: String,
        org: String,
    }

    impl Asks for Assistant {
        fn ask(&self, call: Call) -> Stream {
            let (told, chunks) = unbounded();
            let (stop, stopped) = futures::channel::oneshot::channel::<()>();
            let request = web::request(&self.base, &self.org, &call);
            wasm_bindgen_futures::spawn_local(async move {
                let Some(request) = request else {
                    log::warn!("the browser does not make this call to the Assistant");
                    return fail(&told);
                };
                let Ok(abort) = web_sys::AbortController::new() else {
                    return fail(&told);
                };
                let signal = abort.signal();
                let answer = std::pin::pin!(answer(request, &signal, &told));
                // The page let the call go: the server hears it too, and stops the answer.
                if let futures::future::Either::Right(_) = futures::future::select(answer, stopped).await {
                    abort.abort();
                }
            });
            Stream {
                chunks,
                _stop: Some(Box::new(stop)),
            }
        }
    }

    /// The answer Desktop's shell gives when nothing answers: the page then says that it is offline.
    fn fail(told: &UnboundedSender<Chunk>) {
        let (status, error, detail) = rules::UNREACHABLE;
        let body = serde_json::json!({ "error": error, "detail": detail }).to_string();
        let head = Chunk::Head {
            status,
            content_type: "application/json".into(),
        };
        for chunk in [head, Chunk::Data(body.into_bytes()), Chunk::End] {
            told.unbounded_send(chunk).ok();
        }
    }

    async fn answer(
        (method, address, body): web::Request,
        signal: &web_sys::AbortSignal,
        told: &UnboundedSender<Chunk>,
    ) {
        let sent = Fetch::default()
            .send_until(method, &address, &[], body.map(Bytes::from), Some(signal))
            .await;
        let response = match sent {
            Ok(response) => response,
            Err(error) => {
                log::warn!("assistant: {error}");
                return fail(told);
            }
        };
        let kind = response.headers().get("content-type").ok().flatten();
        told.unbounded_send(Chunk::Head {
            status: response.status(),
            content_type: kind.unwrap_or_default(),
        })
        .ok();
        let reader = response.body().and_then(|body| {
            body.get_reader()
                .dyn_into::<web_sys::ReadableStreamDefaultReader>()
                .ok()
        });
        while let Some(reader) = &reader {
            let Ok(piece) = JsFuture::from(reader.read()).await else {
                told.unbounded_send(Chunk::Broken).ok();
                return;
            };
            // `{ done: true }` has no value.
            let value = js_sys::Reflect::get(&piece, &"value".into()).unwrap_or(JsValue::UNDEFINED);
            let Ok(bytes) = value.dyn_into::<Uint8Array>() else {
                break;
            };
            told.unbounded_send(Chunk::Data(bytes.to_vec())).ok();
        }
        told.unbounded_send(Chunk::End).ok();
    }

    async fn orgs(token: &str) -> std::result::Result<serde_json::Value, Failure> {
        Ok(nexus_client_core::org::list(&Fetch::signed_in(token)).await?)
    }

    async fn new_chat(token: &str, model: Option<&str>) -> std::result::Result<String, Failure> {
        Ok(chat::start(&Fetch::signed_in(token), model).await?.id)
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
    fn a_static_host_or_a_signed_out_visitor_is_signed_out() {
        assert!(signed_out(404, None));
        assert!(signed_out(200, Some("text/html; charset=utf-8")));
        assert!(!signed_out(200, Some("application/json")));
        assert!(!signed_out(500, Some("application/json")));
    }
}
