use std::cell::{Cell, OnceCell};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Context;
use crate::error::{CliError, Error, Result};

use super::service::{Place, Way, way};
use super::{
    ACCESS_REFUSED, CALL_WAIT, CONNECT_WAIT, DESKTOP_UNAVAILABLE, NO_ACCESS, NO_ANSWER, NOT_INSTALLED,
    NOT_INSTALLED_HINT, SESSION_NOT_FOUND, client_name, in_session, message_of, save_token, saved_token,
    session_not_found, socket,
};

/// One request line to the app and its one reply line.
pub fn exchange(path: &Path, request: &Value, wait: Duration) -> Result<Value> {
    exchange_with(path, request, wait, false, &Cell::new(false), || {})
}

/// Whether a failed exchange with the app means nobody listens on its socket, so the background service may answer
/// instead: the connect itself found nothing there (a socket left by an app that died). A failure once the request
/// may have gone out never does: the app may have acted on it.
#[cfg_attr(not(unix), allow(dead_code))]
fn nobody_listening(connecting: bool, kind: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind;
    connecting && matches!(kind, ErrorKind::NotFound | ErrorKind::ConnectionRefused)
}

/// `gone` is set when [`nobody_listening`].
#[cfg(unix)]
fn exchange_with(
    path: &Path,
    request: &Value,
    wait: Duration,
    limited: bool,
    gone: &Cell<bool>,
    sent: impl FnOnce(),
) -> Result<Value> {
    use super::{NOT_RUNNING, NOT_RUNNING_HINT};
    use std::io::{BufRead, BufReader, ErrorKind, Write};

    let start = Instant::now();
    let socket_error = |error: std::io::Error| {
        let failure = CliError::hint(NOT_RUNNING, NOT_RUNNING_HINT);
        if limited && matches!(error.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) {
            failure.with_code(DESKTOP_UNAVAILABLE)
        } else {
            failure
        }
    };
    let mut stream = std::os::unix::net::UnixStream::connect(path).map_err(|error| {
        gone.set(nobody_listening(true, error.kind()));
        socket_error(error)
    })?;
    let left = || {
        if limited {
            wait.saturating_sub(start.elapsed())
        } else {
            wait
        }
    };
    if left().is_zero() {
        return Err(CliError::new(NO_ANSWER).into());
    }
    let _ = stream.set_write_timeout(Some(left().min(Duration::from_secs(5))));
    writeln!(stream, "{request}").map_err(socket_error)?;
    sent();
    let wait = left();
    if wait.is_zero() {
        return Err(CliError::new(NO_ANSWER).into());
    }
    let _ = stream.set_read_timeout(Some(wait));
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .map_err(|_| CliError::new(NO_ANSWER))?;
    serde_json::from_str(&line).map_err(|_| CliError::new("Nexus for desktop's answer did not read.").into())
}

#[cfg(not(unix))]
fn exchange_with(_: &Path, _: &Value, _: Duration, _: bool, _: &Cell<bool>, _: impl FnOnce()) -> Result<Value> {
    Err(no_app_endpoint().into())
}

/// Whether the app's socket is there. No test connection: each one would be an empty request the app has to read, and
/// a one-answer listener would spend its answer on it. A socket left by an app that died still counts: the call finds
/// nobody listening there and turns to the service then ([`Desktop::call`]).
#[cfg(unix)]
fn app_answers(path: &Path) -> bool {
    path.exists()
}

#[cfg(not(unix))]
fn app_answers(_: &Path) -> bool {
    false
}

/// No socket of the app to ask: Windows has none, so it reaches the sessions only through the background service.
fn no_app_endpoint() -> CliError {
    if cfg!(windows) {
        CliError::hint(
            "Nexus for desktop runs the sessions in its own window, which the nexus CLI cannot reach on Windows.",
            "Turn on Settings › App › Keep agents running when Nexus quits, and restart Nexus.",
        )
    } else {
        CliError::new("Outside access needs Nexus for desktop on macOS or Linux.")
    }
}

/// Whether a command in a Nexus session may make this call: read, or message as its own session. Starting, stopping
/// and messaging as the person need a person outside the session.
fn session_may(name: Option<&str>, arguments: &Value) -> bool {
    let scoped_send = name == Some("send_message") && arguments["as_session"].is_object();
    scoped_send || matches!(name, Some("list_sessions" | "show_session" | "find_app_action"))
}

/// A connection to the app as one client: its socket, its name, and its token once granted. In a Nexus session the
/// name is the session's own client ([`client_name`]), so a grant saved for the person is never used there.
///
/// While the app does not answer, [`Desktop::call`] goes to the app's background service instead
/// (`sessions_service.rs`), and starts it when none runs. `send`, `connect` and `mcp` stay the app's: another client
/// asks the person for access there.
pub struct Desktop<'a> {
    ctx: &'a Context,
    path: Option<PathBuf>,
    client: String,
    wait_limit: Option<(Instant, Duration)>,
    final_read: Option<Instant>,
    access_requested: Cell<bool>,
    /// The background service the calls go to, once chosen; None: the app.
    service: OnceCell<Option<Place>>,
    /// Nobody listened on the app's socket ([`nobody_listening`]).
    app_gone: Cell<bool>,
    /// The service the calls turned to once the app's socket was found stale.
    fallback: OnceCell<Place>,
}

impl<'a> Desktop<'a> {
    pub fn new(ctx: &'a Context, client: &str) -> Result<Desktop<'a>> {
        Ok(Desktop {
            ctx,
            path: socket(ctx),
            client: client_name(client, in_session(ctx)),
            wait_limit: None,
            final_read: None,
            access_requested: Cell::new(false),
            service: OnceCell::new(),
            app_gone: Cell::new(false),
            fallback: OnceCell::new(),
        })
    }

    fn app_path(&self) -> Result<&Path> {
        self.path.as_deref().ok_or_else(|| no_app_endpoint().into())
    }

    /// The background service to call, chosen once ([`way`]): None while the app answers.
    fn service(&self) -> Result<Option<&Place>> {
        if let Some(place) = self.fallback.get() {
            return Ok(Some(place));
        }
        if let Some(chosen) = self.service.get() {
            return Ok(chosen.as_ref());
        }
        let chosen = self.choose(self.path.as_deref().is_some_and(app_answers))?;
        Ok(self.service.get_or_init(|| chosen).as_ref())
    }

    /// [`way`] for this computer, starting the service when it says so.
    fn choose(&self, app_answers: bool) -> Result<Option<Place>> {
        let place = Place::here(self.ctx);
        let running = place.as_ref().is_some_and(Place::running);
        let chosen = match way(
            app_answers,
            place.is_some(),
            running,
            place.as_ref().is_some_and(Place::store_held),
            crate::recordings::desktop_binary(self.ctx),
        ) {
            Way::App => None,
            Way::Service => place,
            Way::Start(program) => {
                let place = place.ok_or_else(|| CliError::new(NOT_INSTALLED))?;
                self.ctx.io.err("Starting Nexus for desktop's background service…");
                place.start(&program).map_err(CliError::new)?;
                Some(place)
            }
            Way::NotInstalled => {
                let error = CliError::hint(NOT_INSTALLED, NOT_INSTALLED_HINT);
                return Err(match self.wait_limit {
                    Some(_) => error.with_code(DESKTOP_UNAVAILABLE),
                    None => error,
                }
                .into());
            }
        };
        Ok(chosen)
    }

    /// Calls tool `name` on the background service, which needs no grant: this person can read its token.
    fn call_service(&self, place: &Place, name: &str, arguments: Value) -> Result<Value> {
        if in_session(self.ctx) && !session_may(Some(name), &arguments) {
            return Err(CliError::new("This action needs a person outside the session.").into());
        }
        let (wait, _) = self.wait(CALL_WAIT)?;
        place.call(name, &arguments, wait).map_err(|text| {
            let error = if name == "show_session"
                && session_not_found(&text, arguments["session_id"].as_str().unwrap_or_default())
            {
                self.cli_error(text, SESSION_NOT_FOUND)
            } else {
                CliError::new(text)
            };
            error.into()
        })
    }

    /// The name this connection asks for access with.
    pub fn client(&self) -> &str {
        &self.client
    }

    /// Bound every request by the time left for the command.
    pub(crate) fn with_wait_limit(mut self, start: Instant, timeout: Duration) -> Self {
        self.wait_limit = Some((start, timeout));
        self
    }

    /// Give the final authenticated read time to query the app after the deadline.
    pub(crate) fn start_final_read(&mut self) {
        self.final_read = Some(Instant::now());
    }

    /// How long a call may wait: `timeout`, within the command's limit; and whether there is a limit.
    fn wait(&self, timeout: Duration) -> Result<(Duration, bool)> {
        let limit = self
            .final_read
            .map(|start| (start, Duration::from_secs(3)))
            .or(self.wait_limit);
        let wait = limit.map_or(timeout, |(start, limit)| {
            timeout.min(limit.saturating_sub(start.elapsed()))
        });
        if wait.is_zero() {
            return Err(CliError::new(NO_ANSWER).into());
        }
        Ok((wait, limit.is_some()))
    }

    fn exchange(&self, request: &Value, timeout: Duration) -> Result<Value> {
        let (wait, limited) = self.wait(timeout)?;
        exchange_with(self.app_path()?, request, wait, limited, &self.app_gone, || {})
    }

    /// Asks for access and saves the token if the person approves in the app.
    pub fn connect(&self, scope: &str) -> Result<(String, String)> {
        let prompt = || {
            self.ctx.io.err(&format!(
                "Approve “{}” in Nexus for desktop: it asks you now.",
                self.client
            ));
        };
        let request = json!({"client": self.client, "connect": scope});
        let reply = if let Some((start, limit)) = self.wait_limit {
            if self.access_requested.get() || self.final_read.is_some() {
                return Err(CliError::new(NO_ANSWER).into());
            }
            let wait = CONNECT_WAIT.min(limit.saturating_sub(start.elapsed()));
            if wait.is_zero() {
                return Err(CliError::new(NO_ANSWER).into());
            }
            exchange_with(self.app_path()?, &request, wait, true, &self.app_gone, || {
                self.access_requested.set(true);
                prompt();
            })
            .map_err(|error| {
                if self.access_requested.get() {
                    self.access_refused(&message_of(&error))
                } else {
                    error
                }
            })?
        } else {
            // The prompt once the request is out: a stale socket asks nobody.
            exchange_with(self.app_path()?, &request, CONNECT_WAIT, false, &self.app_gone, prompt)?
        };
        let (Some(token), Some(granted)) = (reply["token"].as_str(), reply["scope"].as_str()) else {
            let why = reply["error"]["message"].as_str().unwrap_or("no answer");
            return Err(self.access_refused(why));
        };
        save_token(self.ctx, &self.client, Some(token))?;
        Ok((token.to_string(), granted.to_string()))
    }

    fn access_refused(&self, why: &str) -> Error {
        self.cli_error(format!("Nexus for desktop did not grant access: {why}"), ACCESS_REFUSED)
            .into()
    }

    pub(super) fn cli_error(&self, message: impl Into<String>, code: &'static str) -> CliError {
        let error = CliError::new(message);
        if self.wait_limit.is_some() {
            error.with_code(code)
        } else {
            error
        }
    }

    pub fn forget(&self) -> Result<()> {
        save_token(self.ctx, &self.client, None)
    }

    /// Sends one MCP message with the saved token, asking for access first when there is none, and once more when the
    /// app no longer knows the token (revoked).
    pub fn send(&self, message: &Value) -> Result<Value> {
        let from_session = in_session(self.ctx);
        if from_session
            && message["method"] == "tools/call"
            && !session_may(message["params"]["name"].as_str(), &message["params"]["arguments"])
        {
            return Err(CliError::new("This action needs a person outside the session.").into());
        }
        let saved = saved_token(self.ctx, &self.client);
        let fresh = saved.is_none();
        let token = match saved {
            Some(token) => token,
            None => self.connect("act")?.0,
        };
        let reply = self.exchange(&json!({"token": token, "message": message}), CALL_WAIT)?;
        if reply["error"]["code"].as_i64() != Some(NO_ACCESS) {
            return Ok(reply);
        }
        self.forget()?;
        if fresh || self.access_requested.get() || self.final_read.is_some() {
            return Ok(reply);
        }
        let token = self.connect("act")?.0;
        self.exchange(&json!({"token": token, "message": message}), CALL_WAIT)
    }

    /// Calls tool `name`: its structured answer, or its error as the CLI's. When nobody listens on the app's socket (an
    /// app that died left it), the call goes to the service instead, as if the socket were not there.
    pub fn call(&self, name: &str, arguments: Value) -> Result<Value> {
        if let Some(place) = self.service()? {
            return self.call_service(place, name, arguments);
        }
        let reply = match self.send(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}
        })) {
            Err(error) if self.app_gone.get() => {
                let Some(place) = self.choose(false)? else {
                    return Err(error);
                };
                let place = self.fallback.get_or_init(|| place);
                return self.call_service(place, name, arguments);
            }
            reply => reply?,
        };
        if let Some(message) = reply["error"]["message"].as_str() {
            let error = if reply["error"]["code"].as_i64() == Some(NO_ACCESS) {
                self.cli_error(message, ACCESS_REFUSED)
            } else {
                CliError::new(message)
            };
            return Err(error.into());
        }
        let result = &reply["result"];
        if result["isError"] == true {
            let text = result["content"][0]["text"].as_str().unwrap_or("The tool failed.");
            let error = if name == "show_session"
                && session_not_found(text, arguments["session_id"].as_str().unwrap_or_default())
            {
                self.cli_error(text, SESSION_NOT_FOUND)
            } else {
                CliError::new(text)
            };
            return Err(error.into());
        }
        Ok(result["structuredContent"].clone())
    }
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;

    use super::nobody_listening;

    #[test]
    fn only_a_connect_that_finds_nobody_turns_to_the_service() {
        assert!(nobody_listening(true, ErrorKind::ConnectionRefused));
        assert!(nobody_listening(true, ErrorKind::NotFound));
        // The socket is there but refuses this person, or the app may have read the request: its error stands.
        assert!(!nobody_listening(true, ErrorKind::PermissionDenied));
        assert!(!nobody_listening(false, ErrorKind::ConnectionRefused));
        assert!(!nobody_listening(false, ErrorKind::NotFound));
    }
}
