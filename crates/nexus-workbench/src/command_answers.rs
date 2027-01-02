//! Idempotency keys of the core protocol's commands (docs/protocol, "Calls that change state"): an app that lost its
//! connection sends a command again with the same key, and gets the first answer. The command does not run again.
//!
//! The answers are in the store, so a key also outlives this process. A message is logged with its key in one
//! transaction ([`crate::send_once`]), so it does not go twice even when the process ends before it answers.
//!
//! An answer about an incognito session stays in memory only ([`Private`]): it can hold the session's title or
//! message, and the session ends with the process anyway. It goes when the session does.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::{Result, Workbench, now_ms};

/// An answer kept in memory: its call, its answer, when, and the incognito sessions it is about.
struct Private {
    call: String,
    answer: String,
    at: i64,
    sessions: Vec<String>,
}

/// The answers about incognito sessions, by key.
static PRIVATE: LazyLock<Mutex<HashMap<String, Private>>> = LazyLock::new(Mutex::default);

fn private() -> std::sync::MutexGuard<'static, HashMap<String, Private>> {
    PRIVATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Forgets every answer about incognito session `id`, as it is deleted.
pub(crate) fn forget_incognito(id: &str) {
    private().retain(|_, kept| !kept.sessions.iter().any(|session| session == id));
}

/// The incognito sessions that `value` names anywhere, added to `into`.
fn incognito_in(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::String(text) if crate::incognito::is(text) && !into.contains(text) => into.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| incognito_in(item, into)),
        Value::Object(fields) => fields.values().for_each(|field| incognito_in(field, into)),
        _ => {}
    }
}

/// What a command's key says.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    /// The key came before with this call. Its answer, as [`Workbench::command_once`] got it.
    Answer(Value),
    /// The key came before with another call.
    Reused,
}

/// `value` with the fields of each object in one order, so the same arguments give the same text.
fn in_order(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by_key(|(name, _)| *name);
            let fields = fields.into_iter().map(|(name, value)| (name.clone(), in_order(value)));
            Value::Object(fields.collect::<Map<_, _>>())
        }
        Value::Array(items) => Value::Array(items.iter().map(in_order).collect()),
        value => value.clone(),
    }
}

fn hex(text: &str) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Workbench {
    /// Runs command `name` with `args` once for `key`. `run` gives the answer and whether to keep it; a repeat that
    /// comes while it runs waits for it. A key belongs to the person who is signed in.
    pub async fn command_once(
        &self,
        name: &str,
        args: &Map<String, Value>,
        key: &str,
        run: impl Future<Output = (Value, bool)>,
    ) -> Result<Kept> {
        let key = hex(&format!("{}\n{key}", self.config().scope));
        // Only a digest: the arguments can hold a file.
        let call = hex(&format!("{name}\n{}", in_order(&Value::Object(args.clone()))));
        let gate = self.creation_gate(&format!("command\n{key}"));
        let _one = gate.lock().await;
        let kept = self.kept_answer(&key, now_ms())?;
        if let Some((first, answer)) = kept {
            if first != call {
                return Ok(Kept::Reused);
            }
            return Ok(Kept::Answer(
                serde_json::from_str(&answer).map_err(|error| error.to_string())?,
            ));
        }
        // Before it runs: a delete forgets the session.
        let args = Value::Object(args.clone());
        let mut sessions = Vec::new();
        incognito_in(&args, &mut sessions);
        let (answer, keep) = run.await;
        incognito_in(&answer, &mut sessions);
        let starts_incognito = args.get("incognito") == Some(&Value::Bool(true));
        // It deleted the incognito sessions it named: nothing of them is kept, this answer neither.
        let deleted = !sessions.is_empty() && !sessions.iter().any(|id| crate::incognito::is(id));
        let incognito = starts_incognito || !sessions.is_empty();
        // The command ran, so its answer goes out even when it cannot be kept.
        if keep && incognito && !deleted {
            let (call, text, at) = (call, answer.to_string(), now_ms());
            let mut kept = private();
            kept.retain(|_, each| each.at >= at - crate::store::COMMAND_KEEP_MS);
            kept.insert(
                key,
                Private {
                    call,
                    answer: text,
                    at,
                    sessions,
                },
            );
        } else if keep
            && !incognito
            && let Err(error) = self
                .store()
                .keep_command_answer(&key, &call, &answer.to_string(), now_ms())
        {
            eprintln!("nexus-workbench: the answer of a command was not kept: {error}");
        }
        Ok(Kept::Answer(answer))
    }

    /// The call that came with `key`, and its answer: from memory for an incognito session, else from the store.
    fn kept_answer(&self, key: &str, now: i64) -> Result<Option<(String, String)>> {
        let fresh = |kept: &Private| kept.at >= now - crate::store::COMMAND_KEEP_MS;
        if let Some(kept) = private().get(key).filter(|kept| fresh(kept)) {
            return Ok(Some((kept.call.clone(), kept.answer.clone())));
        }
        self.store().command_answer(key, now)
    }
}
