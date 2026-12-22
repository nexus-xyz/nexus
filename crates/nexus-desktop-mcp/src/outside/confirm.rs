//! The person confirms each high-impact call in the app: a start, a stop, a message as the person, or an approval's
//! answer ([`high_impact`]).
//!
//! The socket cannot prove who connected. [`super::caller`] reads the process ancestry, and a process can leave it:
//! it can drop `NEXUS_SESSION_ID` and detach, or ask another of the person's programs to run a command. A grant's
//! token is no proof either: an agent without the sandbox runs as the same user and can read it. So a caller that the
//! ancestry does not place in a session is not taken to be the person. The app shows the call, and it runs only when
//! the person allows it. A prompt left for [`CONFIRM_WAIT`] denies.

use serde_json::{Map, Value};
use std::sync::mpsc;
use std::time::Duration;

use super::tools::{ANSWER_APPROVAL, SEND, START, STOP, as_session};
use super::{ConsentRequest, Host, MAX_PENDING, Outside, grants};

/// How long a confirmation waits for the person. Below the CLI's wait for a call (120 s), so the call still runs.
pub const CONFIRM_WAIT: Duration = Duration::from_secs(90);
/// The most of a client's text a confirmation shows, in characters.
const MAX_SHOWN: usize = 160;

/// A refusal's code: the person denied the call, or nobody answered.
pub const NOT_CONFIRMED: &str = "not_confirmed";
/// A refusal's code: another prompt from this client already waits for the person.
pub const BUSY: &str = "busy";

/// Whether a call of `name` with `args` needs the person to confirm it: a start, a stop, an approval's answer, or a
/// message without `as_session`. A message with `as_session` is that session's own, checked by its send token.
pub fn high_impact(name: &str, args: &Map<String, Value>) -> bool {
    match name {
        START | STOP | ANSWER_APPROVAL => true,
        SEND => matches!(as_session(args), Ok(None)),
        _ => false,
    }
}

/// The client's text as the prompt shows it: on one line, without control characters, cut to [`MAX_SHOWN`].
fn shown(args: &Map<String, Value>, key: &str) -> String {
    let text = args.get(key).and_then(Value::as_str).unwrap_or_default();
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_SHOWN) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// What the call asks to do, as the prompt's title ends: "start a session in nexus: “fix the build”".
pub fn describe(name: &str, args: &Map<String, Value>) -> String {
    match name {
        START => format!(
            "start a session in {}: “{}”",
            shown(args, "project"),
            shown(args, "prompt")
        ),
        STOP => format!("stop session {}", shown(args, "session_id")),
        SEND => format!(
            "message session {} as you: “{}”",
            shown(args, "session_id"),
            shown(args, "text")
        ),
        ANSWER_APPROVAL => format!(
            "{} approval {} in session {}",
            shown(args, "decision"),
            shown(args, "request_id"),
            shown(args, "session_id")
        ),
        // Only the tools [`high_impact`] names come here.
        _ => format!("run {name}"),
    }
}

impl Outside {
    /// Asks the person to allow `client`'s call of `name`. Ok when they allow it; else the refusal's code and message.
    pub(super) fn confirm(
        &self,
        host: &dyn Host,
        client: &str,
        name: &str,
        args: &Map<String, Value>,
    ) -> Result<(), (&'static str, String)> {
        let (reply, answer) = mpsc::channel();
        let request = ConsentRequest {
            id: uuid::Uuid::new_v4().simple().to_string(),
            client: client.to_string(),
            scope: grants::Scope::Act,
            at: grants::now_s(),
            // A session's process never gets here: every call confirmed acts as the person ([`tools::person_acts`]).
            from_session: false,
            action: Some(describe(name, args)),
        };
        {
            let mut waiting = self.waiting();
            if waiting.len() >= MAX_PENDING || waiting.values().any(|(other, _)| other.client == client) {
                return Err((
                    BUSY,
                    "Another request from this client is waiting for the person in Nexus. Try again once they answer it."
                        .into(),
                ));
            }
            waiting.insert(request.id.clone(), (request.clone(), reply));
        }
        host.ask(&request);
        let decided = answer.recv_timeout(self.confirm_wait);
        self.waiting().remove(&request.id);
        host.changed();
        match decided {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err((NOT_CONFIRMED, "The person did not allow this in Nexus.".into())),
            Err(_) => Err((
                NOT_CONFIRMED,
                "Nobody allowed this in Nexus in time. The person confirms each start, stop and message as them."
                    .into(),
            )),
        }
    }
}

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;
