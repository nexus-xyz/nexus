//! The person confirms each high-impact call in the app: a start, a stop, a message as the person, an approval's
//! answer, or a schedule's run ([`high_impact`]).
//!
//! The socket cannot prove who connected. [`super::caller`] reads the process ancestry, and a process can leave it:
//! it can drop `NEXUS_SESSION_ID` and detach, or ask another of the person's programs to run a command. A grant's
//! token is no proof either: an agent without the sandbox runs as the same user and can read it. So a caller that the
//! ancestry does not place in a session is not taken to be the person. The app shows the call, and it runs only when
//! the person allows it.
//!
//! - The prompt's title is the app's own words ([`what`]). What the client chose (its name, the project, the prompt)
//!   shows below as quoted data ([`details`]), with the program at the other end of the socket.
//! - A prompt left for [`CONFIRM_WAIT`] denies. Each denial makes the client wait longer before it may ask again, and
//!   [`SUSPEND_AFTER`] denials in a row suspend its grant until the person resumes it in Settings.
//! - A call the person allowed runs only while its client still waits for the answer.

use serde_json::{Map, Value};
use std::time::Duration;

use super::prompts::Refused;
use super::tools::{ANSWER_APPROVAL, SEND, START, STOP, as_session};
use super::{ConsentRequest, Host, Outside, Peer, grants};

/// How long a confirmation waits for the person. Below the CLI's wait for a call (120 s), so the call still runs.
pub const CONFIRM_WAIT: Duration = Duration::from_secs(90);
/// After this many denials in a row, the client's grant is suspended.
pub const SUSPEND_AFTER: u32 = 3;
/// The most of one value a client sent that the prompt shows, in characters.
const MAX_SHOWN: usize = 80;

/// The tool that runs a schedule now.
pub use super::schedules::RUN as RUN_SCHEDULE;

/// A refusal's code: the person denied the call, or nobody answered.
pub const NOT_CONFIRMED: &str = "not_confirmed";
/// A refusal's code: another confirmation from this client already waits for the person.
pub const BUSY: &str = "busy";
/// A refusal's code: the person denied this client lately; it may ask again later.
pub const BACKED_OFF: &str = "backed_off";
/// A refusal's code: the client closed the connection before the person allowed the call, so it did not run.
pub const CLOSED: &str = "closed";

/// Whether a call of `name` with `args` needs the person to confirm it: a start, a stop, an approval's answer, a
/// schedule's run, or a message without `as_session`. A message with `as_session` is that session's own, checked by its
/// send token.
pub fn high_impact(name: &str, args: &Map<String, Value>) -> bool {
    match name {
        START | STOP | ANSWER_APPROVAL | RUN_SCHEDULE => true,
        SEND => matches!(as_session(args), Ok(None)),
        _ => false,
    }
}

/// What the call asks to do, in the app's own words: the prompt's title ends with it. Nothing the client sent.
pub fn what(name: &str) -> &'static str {
    match name {
        START => "start a session",
        STOP => "stop a session",
        SEND => "message a session as you",
        ANSWER_APPROVAL => "answer an approval",
        RUN_SCHEDULE => "run a schedule now",
        _ => "act as you",
    }
}

/// The values the client sent that the person should see, each as `Label: “value”`.
pub fn details(name: &str, args: &Map<String, Value>) -> Vec<String> {
    let fields: &[(&str, &str)] = match name {
        START => &[("Project", "project"), ("Prompt", "prompt")],
        STOP => &[("Session", "session_id")],
        SEND => &[("Session", "session_id"), ("Message", "text")],
        ANSWER_APPROVAL => &[("Session", "session_id"), ("Decision", "decision")],
        RUN_SCHEDULE => &[("Schedule", "schedule_id")],
        _ => &[],
    };
    fields
        .iter()
        .map(|(label, key)| format!("{label}: “{}”", shown(args, key)))
        .collect()
}

/// A value the client sent, as the prompt shows it: on one line, without control characters, cut to [`MAX_SHOWN`].
fn shown(args: &Map<String, Value>, key: &str) -> String {
    let text = args.get(key).and_then(Value::as_str).unwrap_or_default();
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_SHOWN) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// What a client that must wait reads.
pub fn backed_off_message(left: Duration) -> String {
    format!(
        "The person denied this client's last request in Nexus. Ask again in {} s.",
        left.as_secs().max(1)
    )
}

impl Outside {
    /// Asks the person to allow `client`'s call of `name` from `peer`. Ok when they allow it and the client still
    /// waits; else the refusal's code and message.
    pub(super) fn confirm(
        &self,
        host: &dyn Host,
        client: &str,
        name: &str,
        args: &Map<String, Value>,
        peer: &Peer,
    ) -> Result<(), (&'static str, String)> {
        let request = ConsentRequest {
            id: uuid::Uuid::new_v4().simple().to_string(),
            client: client.to_string(),
            scope: grants::Scope::Act,
            at: grants::now_s(),
            // A session's process never gets here: every call confirmed acts as the person ([`tools::person_acts`]).
            from_session: false,
            action: Some(what(name).into()),
            details: details(name, args),
            process: peer.process.clone(),
        };
        let answer = match self.prompts.open(&request) {
            Ok(answer) => answer,
            Err(Refused::Busy) => {
                return Err((
                    BUSY,
                    "Another request from this client is waiting for the person in Nexus. Try again once they answer it."
                        .into(),
                ));
            }
            Err(Refused::BackedOff(left)) => return Err((BACKED_OFF, backed_off_message(left))),
        };
        host.ask(&request);
        let decided = answer.recv_timeout(self.confirm_wait);
        self.prompts.close(&request.id);
        let refused = match decided {
            Ok(Some(_)) if (peer.open)() => {
                self.prompts.forgive(client);
                host.changed();
                return Ok(());
            }
            Ok(Some(_)) => {
                host.changed();
                return Err((
                    CLOSED,
                    "The client left before the person allowed the call, so it did not run.".into(),
                ));
            }
            Ok(None) => "The person did not allow this in Nexus.",
            Err(_) => "Nobody allowed this in Nexus in time. The person confirms each start, stop and message as them.",
        };
        if self.prompts.strike(client) >= SUSPEND_AFTER {
            // Saving can fail; the suspension holds in memory until the app quits.
            let _ = self.grants().suspend(client);
        }
        host.changed();
        Err((NOT_CONFIRMED, refused.into()))
    }
}

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;
