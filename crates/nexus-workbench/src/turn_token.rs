//! The turn token of a session Gateway owns: what lets a bot's tool call act inside the turn of the input it serves.
//!
//! Gateway gives one token per input (`wb_send`'s `turnToken`, or `wb_turn_token` later: a renewal, or the resupply
//! a resumed turn needs). The host keeps it in memory only: never in the log, the store, an agent's environment or a
//! child process. [`Workbench::turn_token_for`] lends it to one Gateway call made by one of the host's own tools, and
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

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::event::{StoredEvent, WbEvent};
use crate::gateway_owned::{GATEWAY_OWNED_REFUSAL, Origin, origin};
use crate::store::ReceiptState;
use crate::{Result, Workbench};

/// How long a call waits for the agent's `Tool` event: the agent streams it while its MCP client already calls.
const TOOL_WAIT: Duration = Duration::from_secs(3);
/// How long a call of a turn with no token yet waits for one: a resumed turn's, until Gateway gives it again.
const TOKEN_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);

pub const NO_TOKEN: &str =
    "bot_turn_token_missing: Gateway did not give this turn's token in time. Try the tool again.";

/// The tokens held for Gateway-owned sessions, and the `Tool` calls that already used theirs.
#[derive(Default)]
pub(crate) struct Tokens {
    /// session → input id → token.
    tokens: std::sync::Mutex<HashMap<String, HashMap<String, String>>>,
    /// (session, `Tool` id) of each call that used its token.
    lent: std::sync::Mutex<HashSet<(String, String)>>,
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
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
fn arguments(value: Option<&Value>) -> Value {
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

impl Workbench {
    /// Keeps `token` for input `message_id` of Gateway-owned session `thread_id`, in place of any it had: Gateway's
    /// own stream only. Tokens of inputs that ended are dropped.
    pub fn set_turn_token(&self, thread_id: &str, message_id: &str, token: &str) -> Result<()> {
        if origin() == Some(Origin::Client) {
            return Err(GATEWAY_OWNED_REFUSAL.into());
        }
        if !self.gateway_owned(thread_id) {
            return Err(crate::bot_turns::NOT_OWNED_REFUSAL.into());
        }
        if self.fenced(thread_id) {
            return Err(crate::turn_control::FENCED_REFUSAL.into());
        }
        let store = self.store();
        let mut tokens = lock(&self.inner.gateway.tokens.tokens);
        let held = tokens.entry(thread_id.to_string()).or_default();
        held.retain(|input, _| {
            store
                .receipt(thread_id, input)
                .ok()
                .flatten()
                .is_none_or(|receipt| matches!(receipt.state, ReceiptState::Queued | ReceiptState::Started))
        });
        held.insert(message_id.to_string(), token.to_string());
        Ok(())
    }

    /// The session is gone, or fenced: its tokens go.
    pub(crate) fn forget_turn_tokens(&self, thread_id: &str) {
        lock(&self.inner.gateway.tokens.tokens).remove(thread_id);
        lock(&self.inner.gateway.tokens.lent).retain(|(thread, _)| thread != thread_id);
    }

    /// The token for a Gateway call that the host's tool `tool` of MCP server `server` makes for session `thread_id`
    /// with `args` (module doc). None: no token goes. An error when the call is the turn's but Gateway did not give
    /// its token in time.
    pub async fn turn_token_for(
        &self,
        thread_id: &str,
        server: &str,
        tool: &str,
        args: Option<&Value>,
    ) -> Result<Option<String>> {
        if !self.gateway_owned(thread_id) || self.fenced(thread_id) {
            return Ok(None);
        }
        let name = format!("mcp__{server}__{tool}");
        let args = arguments(args);
        let began = Instant::now();
        let input = loop {
            if let Some(input) = self.lend_call(thread_id, &name, &args)? {
                break input;
            }
            if began.elapsed() >= TOOL_WAIT {
                return Ok(None);
            }
            tokio::time::sleep(POLL).await;
        };
        let began = Instant::now();
        loop {
            let token = lock(&self.inner.gateway.tokens.tokens)
                .get(thread_id)
                .and_then(|held| held.get(&input).cloned());
            if token.is_some() {
                return Ok(token);
            }
            if began.elapsed() >= TOKEN_WAIT {
                return Err(NO_TOKEN.into());
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Lends the token of the turn under way to call `name` with `args` when it is one of that turn's open tool
    /// calls: the turn's input id, once per `Tool`.
    fn lend_call(&self, thread_id: &str, name: &str, args: &Value) -> Result<Option<String>> {
        let Some(live) = self.live(thread_id) else {
            return Ok(None);
        };
        let Some(turn_id) = live.state().turns.front().map(|turn| turn.id.clone()) else {
            return Ok(None);
        };
        let Some(receipt) = self.store().receipt_of_turn(thread_id, &turn_id)?.filter(|r| !r.cut) else {
            return Ok(None);
        };
        let after = receipt.turn_seq.unwrap_or_default().saturating_sub(1);
        let events = self.reader().events_after(thread_id, after)?;
        let mut lent = lock(&self.inner.gateway.tokens.lent);
        let lent_here: HashSet<String> = lent
            .iter()
            .filter(|(thread, _)| thread == thread_id)
            .map(|(_, id)| id.clone())
            .collect();
        let Some(tool_id) = matching_call(&events, &turn_id, name, args, &lent_here) else {
            return Ok(None);
        };
        lent.insert((thread_id.to_string(), tool_id));
        Ok(Some(receipt.message_id))
    }
}

#[cfg(test)]
#[path = "turn_token_tests.rs"]
mod tests;
