use std::collections::HashSet;

use super::{Asking, Driver, Out, Value, field, json};

const ALLOW_ONCE: &str = "allow_once";
const REJECT_ONCE: &str = "reject_once";
pub(super) const ALLOW_ALWAYS: &str = "allow_always";
const REJECT_ALWAYS: &str = "reject_always";

pub(super) fn valid_options(options: &[Value], generic: bool) -> bool {
    let mut kinds = HashSet::new();
    let mut ids = HashSet::new();
    for option in options {
        let Some(kind @ (ALLOW_ONCE | REJECT_ONCE | ALLOW_ALWAYS | REJECT_ALWAYS)) = field(option, "kind") else {
            return false;
        };
        let Some(id) = field(option, "optionId").filter(|id| !id.trim().is_empty()) else {
            return false;
        };
        if !kinds.insert(kind) || !ids.insert(id) {
            return false;
        }
    }
    if generic {
        kinds.contains(ALLOW_ONCE) && kinds.contains(REJECT_ONCE)
    } else {
        !kinds.is_empty()
    }
}

impl Driver {
    pub(super) fn resolve_approval(&mut self, request_id: &str, allow: bool, picked: Option<&Value>) -> Vec<Out> {
        let Some(asking) = self.asking.remove(request_id) else {
            return Vec::new();
        };
        let kinds: &[&str] = match (allow, self.profile.is_generic(), picked.is_some()) {
            (true, false, true) => &[ALLOW_ONCE, ALLOW_ALWAYS],
            (true, _, _) => &[ALLOW_ONCE],
            (false, false, _) => &[REJECT_ONCE, REJECT_ALWAYS],
            (false, true, _) => &[REJECT_ONCE],
        };
        let option = offered_option(&asking, kinds, picked);
        if (!allow || option.is_none())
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

fn offered_option<'a>(asking: &'a Asking, kinds: &[&str], picked: Option<&Value>) -> Option<&'a Value> {
    kinds.iter().find_map(|kind| {
        let option = asking
            .options
            .iter()
            .find(|option| field(option, "kind") == Some(kind))?;
        let id = option.get("optionId")?;
        picked.is_none_or(|picked| id == picked).then_some(id)
    })
}
