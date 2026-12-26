//! The turn token of a session Gateway owns: what lets a bot's tool call act inside the turn of the input it serves.
//!
//! Gateway gives one token per input (`wb_send`'s `turnToken`, or `wb_turn_token` later: a renewal, or the resupply
//! a resumed turn needs). The host keeps it in memory only: never in the log, the store, an agent's environment or a
//! child process. [`crate::Workbench::turn_token_for`] lends it to one Gateway call made by one of the host's own tools, and
//! only when that call is a tool call the agent made in the turn under way:
//!
//! - the turn under way carries an input (its receipt is `started`, not cut), in a session that is not fenced;
//! - the log holds an open `Tool` event of that turn (no `ToolResult` yet) with the same tool, server and arguments;
//! - that `Tool`'s root, followed up its `parent` chain, was emitted after this turn's `TurnStart`: a background
//!   sub-agent started in an earlier turn gets nothing now;
//! - each `Tool` lends the token once.
//!
//! The agent's own credential (the orchestra grant) is per run and is in its environment, so every process of the
//! agent holds it, one left from an earlier turn included. The credential says which session calls; only the `Tool`
//! match says which turn. Do not drop that match on the theory that the credential is enough.
//!
//! The `Workbench` methods live in `gateway_owned`; this module keeps the state and the matching.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::event::{StoredEvent, WbEvent};

/// How long a call waits for the agent's `Tool` event: the agent streams it while its MCP client already calls.
pub(crate) const TOOL_WAIT: Duration = Duration::from_secs(3);
/// How long a call of a turn with no token yet waits for one: a resumed turn's, until Gateway gives it again.
pub(crate) const TOKEN_WAIT: Duration = Duration::from_secs(30);
pub(crate) const POLL: Duration = Duration::from_millis(50);

pub const NO_TOKEN: &str =
    "bot_turn_token_missing: Gateway did not give this turn's token in time. Try the tool again.";

/// The tokens held for Gateway-owned sessions, and the `Tool` calls that already used theirs.
#[derive(Default)]
pub(crate) struct Tokens {
    /// session → input id → token.
    pub(crate) tokens: std::sync::Mutex<HashMap<String, HashMap<String, String>>>,
    /// (session, input id, `Tool` id) of each call that used its token; dropped with its input's token.
    pub(crate) lent: std::sync::Mutex<HashSet<(String, String, String)>>,
}

pub(crate) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A tool name as both agents spell it: lower case, with every other character than a letter or digit an `_`.
fn normalized(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Arguments as compared: none and `null` are `{}`.
pub(crate) fn arguments(value: Option<&Value>) -> Value {
    match value {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(value) => value.clone(),
    }
}

/// The open `Tool` in `events` that call `name` with `args` is, for turn `turn_id` (module doc): its id. `lent`: the
/// ids that already used the token.
pub(crate) fn matching_call(
    events: &[StoredEvent],
    turn_id: &str,
    name: &str,
    args: &Value,
    lent: &HashSet<String>,
) -> Option<String> {
    let start = events
        .iter()
        .rposition(|row| matches!(&row.event, WbEvent::TurnStart { turn_id: id } if id == turn_id))?;
    let turn = &events[start + 1..];
    let mut tools: HashMap<&str, (&str, &Value, Option<&str>)> = HashMap::new();
    let mut ended = HashSet::new();
    for row in turn {
        match &row.event {
            WbEvent::Tool {
                id,
                name,
                input,
                parent,
            } => {
                tools.insert(id, (name, input, parent.as_deref()));
            }
            WbEvent::ToolResult { id, .. } => {
                ended.insert(id.as_str());
            }
            _ => {}
        }
    }
    // Its root, up the parent chain, is a call of this turn.
    let rooted = |parent: Option<&str>| {
        let mut parent = parent.map(str::to_owned);
        while let Some(id) = parent {
            match tools.get(id.as_str()) {
                Some((.., up)) => parent = up.map(str::to_owned),
                None => return false,
            }
        }
        true
    };
    let wanted = normalized(name);
    turn.iter().find_map(|row| match &row.event {
        WbEvent::Tool {
            id,
            name,
            input,
            parent,
        } if normalized(name) == wanted
            && arguments(Some(input)) == *args
            && !ended.contains(id.as_str())
            && !lent.contains(id)
            && rooted(parent.as_deref()) =>
        {
            Some(id.clone())
        }
        _ => None,
    })
}

#[cfg(test)]
#[path = "turn_token_tests.rs"]
mod tests;
