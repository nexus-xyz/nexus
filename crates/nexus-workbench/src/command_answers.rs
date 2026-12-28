//! Idempotency keys of the core protocol's commands (docs/protocol, "Calls that change state"): an app that lost its
//! connection sends a command again with the same key, and gets the first answer. The command does not run again.
//!
//! The answers are in the store, so a key also outlives this process. A message is logged with its key in one
//! transaction ([`crate::send_once`]), so it does not go twice even when the process ends before it answers.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::{Result, Workbench, now_ms};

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
        let kept = self.store().command_answer(&key, now_ms())?;
        if let Some((first, answer)) = kept {
            if first != call {
                return Ok(Kept::Reused);
            }
            return Ok(Kept::Answer(
                serde_json::from_str(&answer).map_err(|error| error.to_string())?,
            ));
        }
        let (answer, keep) = run.await;
        // The command ran, so its answer goes out even when it cannot be kept.
        if keep
            && let Err(error) = self
                .store()
                .keep_command_answer(&key, &call, &answer.to_string(), now_ms())
        {
            eprintln!("nexus-workbench: the answer of a command was not kept: {error}");
        }
        Ok(Kept::Answer(answer))
    }
}
