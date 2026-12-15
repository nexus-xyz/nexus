use std::collections::HashSet;

use serde_json::Map;

use super::{Asking, Driver, Out, Value, field, json};

const ALLOW_ONCE: &str = "allow_once";
const REJECT_ONCE: &str = "reject_once";
pub(super) const ALLOW_ALWAYS: &str = "allow_always";
const REJECT_ALWAYS: &str = "reject_always";

pub(super) fn valid_generic_options(options: &[Value]) -> bool {
    let mut once = HashSet::new();
    let mut ids = HashSet::new();
    for option in options {
        let Some(kind @ (ALLOW_ONCE | REJECT_ONCE | ALLOW_ALWAYS | REJECT_ALWAYS)) = field(option, "kind") else {
            return false;
        };
        let Some(id) = field(option, "optionId").filter(|id| !id.trim().is_empty()) else {
            return false;
        };
        if !ids.insert(id) || (matches!(kind, ALLOW_ONCE | REJECT_ONCE) && !once.insert(kind)) {
            return false;
        }
    }
    once.contains(ALLOW_ONCE) && once.contains(REJECT_ONCE)
}

/// The first reported values of fields that can change what a person approves.
#[derive(Default)]
pub(super) struct ToolSnapshot {
    fields: Map<String, Value>,
    conflicted: bool,
}

impl ToolSnapshot {
    fn observe(&mut self, update: &Value, pending: bool) -> bool {
        for key in ["kind", "title", "name", "rawInput", "content", "locations"] {
            let Some(value) = update.get(key) else { continue };
            if let Some(previous) = self.fields.get(key) {
                self.conflicted |= value != previous;
            } else if !value.is_null() && !value.as_array().is_some_and(Vec::is_empty) {
                self.conflicted |= pending;
                self.fields.insert(key.into(), value.clone());
            }
        }
        self.conflicted
    }
}

impl Driver {
    pub(super) fn conflicting_tool_snapshot(&mut self, id: &str, update: &Value) -> bool {
        let pending = self.asking.values().any(|ask| ask.call.as_deref() == Some(id));
        let snapshot = &mut self.calls.entry(id.into()).or_default().permission_snapshot;
        snapshot.conflicted |= pending && field(update, "status").is_some_and(|status| status != "pending");
        snapshot.observe(update, pending)
    }

    pub(super) fn cancel_tool_approvals(&mut self, id: &str) -> Vec<Out> {
        let mut out = Vec::new();
        self.asking.retain(|request_id, ask| {
            if ask.call.as_deref() != Some(id) {
                return true;
            }
            out.push(Self::cancelled_approval(&ask.rpc));
            out.push(Out::Cancelled {
                request_id: request_id.clone(),
            });
            false
        });
        out
    }

    pub(super) fn resolve_approval(&mut self, request_id: &str, allow: bool, picked: Option<&Value>) -> Vec<Out> {
        let Some(asking) = self.asking.remove(request_id) else {
            return Vec::new();
        };
        let generic = self.profile.is_generic();
        let option = if generic {
            let kind = if allow { ALLOW_ONCE } else { REJECT_ONCE };
            option_of_kind(&asking, kind).filter(|id| picked.is_none_or(|picked| picked == *id))
        } else {
            legacy_option(&asking, allow, picked)
        };
        if (!allow || generic && option.is_none())
            && let Some(call) = &asking.call
        {
            self.open_calls.remove(call);
        }
        let reply = match option {
            Some(id) => Self::answer(
                &asking.rpc,
                json!({ "outcome": { "outcome": "selected", "optionId": id } }),
            ),
            None => Self::cancelled_approval(&asking.rpc),
        };
        vec![reply]
    }
}

fn option_of_kind<'a>(asking: &'a Asking, kind: &str) -> Option<&'a Value> {
    asking
        .options
        .iter()
        .find(|option| field(option, "kind") == Some(kind))?
        .get("optionId")
}

fn legacy_option<'a>(asking: &'a Asking, allow: bool, picked: Option<&Value>) -> Option<&'a Value> {
    if allow {
        let explicit = picked.and_then(|picked| {
            asking
                .options
                .iter()
                .filter_map(|option| option.get("optionId"))
                .find(|id| *id == picked)
        });
        explicit.or_else(|| option_of_kind(asking, ALLOW_ONCE))
    } else {
        option_of_kind(asking, REJECT_ONCE).or_else(|| option_of_kind(asking, REJECT_ALWAYS))
    }
}
