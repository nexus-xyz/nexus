use std::collections::HashSet;

use serde_json::Map;

use super::{Asking, Driver, Out, Value, WbEvent, field, json};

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

const APPROVAL_FIELDS: &[&str] = &["kind", "title", "name", "rawInput", "content", "locations"];

/// The latest input shown for a call, fixed for the lifetime of each ask.
#[derive(Default)]
pub(super) struct ToolSnapshot {
    fields: Map<String, Value>,
    disputed: HashSet<&'static str>,
    permission_closed: bool,
}

impl ToolSnapshot {
    fn disagrees(&self, key: &str, value: &Value, pending: bool) -> bool {
        let previous = self.fields.get(key);
        !value.is_null() && (pending || previous.is_some()) && previous != material(value)
    }

    fn check_ask(&mut self, frame: &Value, pending: bool) -> bool {
        if !pending && !self.disputed.is_empty() && self.complete_replacement(frame) {
            return false;
        }
        for &key in APPROVAL_FIELDS {
            if !self.disputed.contains(key) && frame.get(key).is_some_and(|value| self.disagrees(key, value, pending)) {
                self.fields.remove(key);
                self.disputed.insert(key);
            }
        }
        !self.disputed.is_empty()
    }

    /// A retry supplies the full preview so it cannot reuse part of a disputed snapshot.
    fn complete_replacement(&self, frame: &Value) -> bool {
        self.fields
            .keys()
            .map(String::as_str)
            .chain(self.disputed.iter().copied())
            .all(|key| frame.get(key).and_then(material).is_some())
    }

    fn require_disclosed_fields(&mut self, frame: &Value) {
        // A refused ask can reveal new input. Remember its field names without accepting its values.
        self.disputed.extend(
            APPROVAL_FIELDS
                .iter()
                .copied()
                .filter(|key| !self.fields.contains_key(*key) && frame.get(*key).and_then(material).is_some()),
        );
    }

    pub(super) fn record(&mut self, frame: &Value) {
        for &key in APPROVAL_FIELDS {
            let Some(value) = frame.get(key).filter(|value| !value.is_null()) else {
                continue;
            };
            if let Some(value) = material(value) {
                self.fields.insert(key.into(), value.clone());
                self.disputed.remove(key);
            } else {
                self.fields.remove(key);
            }
        }
    }

    pub(super) fn approval_input(&self) -> Value {
        // Keep raw input nested so command previews cannot hide the other fields.
        Value::Object(self.fields.clone())
    }
}

fn material(value: &Value) -> Option<&Value> {
    (!value.is_null() && !value.as_array().is_some_and(Vec::is_empty) && !value.as_object().is_some_and(Map::is_empty))
        .then_some(value)
}

impl Driver {
    pub(super) fn tool_approval_blocked(&mut self, id: &str, frame: &Value, asking: bool) -> bool {
        let pending = self.asking.values().any(|ask| ask.call.as_deref() == Some(id));
        let call = self.calls.entry(id.into()).or_default();
        let snapshot = &mut call.permission_snapshot;
        // Once the agent has moved past pending, it cannot request permission for this call again.
        snapshot.permission_closed |= frame
            .get("status")
            .is_some_and(|status| status.as_str() != Some("pending"));
        let conflict = if asking {
            snapshot.check_ask(frame, pending)
        } else {
            let changed = pending
                && APPROVAL_FIELDS.iter().any(|key| {
                    frame
                        .get(*key)
                        .is_some_and(|value| snapshot.disagrees(key, value, true))
                });
            snapshot.record(frame);
            changed
        };
        call.ended || snapshot.permission_closed || conflict
    }

    pub(super) fn observe_permission<'a>(&mut self, params: &'a Value) -> Option<(&'a str, bool)> {
        if !self.matches_session(params) {
            return None;
        }
        let call = &params["toolCall"];
        let id = field(call, "toolCallId").filter(|id| !id.trim().is_empty())?;
        Some((id, self.tool_approval_blocked(id, call, true)))
    }

    pub(super) fn cancel_permission(&mut self, rpc: &Value, frame: &Value, call: Option<&str>) -> Vec<Out> {
        let mut out = Vec::new();
        if let Some(id) = call {
            if let Some(call) = self.calls.get_mut(id) {
                call.permission_snapshot.require_disclosed_fields(frame);
            }
            out = self.cancel_tool_approvals(id);
        }
        out.push(Self::cancelled_approval(rpc));
        out
    }

    pub(super) fn cancel_tool_approvals(&mut self, id: &str) -> Vec<Out> {
        self.open_calls.remove(id);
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
        if !out.is_empty() {
            out.push(Out::Event(WbEvent::Notice {
                text: "The agent changed or replaced the tool request. Nexus cancelled the pending approval.".into(),
            }));
        }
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
