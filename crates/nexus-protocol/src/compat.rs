//! The breaking-change check: compares a new `protocol.json` with an older one (main's copy in CI) and lists each
//! change that breaks a stable operation. Inside version 2 every change adds; a break needs version 3.
//!
//! An app sends arguments and reads answers and pushes. So a stable operation breaks when:
//!
//! - it goes away, drops a level, changes its scope, or leaves a server;
//! - its arguments need a field that older apps do not send, drop a field, or refuse a value they accepted;
//! - its answer or one of its pushes drops a field older apps read, or sends a type or a closed value they do not know;
//! - an error code goes away.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::lint::kind_const;

/// Which way a schema's data flows, seen from the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    /// The app sends it: the server must still accept everything it accepted.
    Sent,
    /// The app reads it: the server must still send everything older apps rely on.
    Read,
}

/// Each breaking change from `old` to `new`, as `"<where>: <what>"`. Empty when `new` only adds, or when the two
/// files speak different protocol versions.
pub fn breaking_changes(old: &Value, new: &Value) -> Vec<String> {
    if old.get("protocol") != new.get("protocol") {
        return Vec::new();
    }
    let mut check = Check {
        old_defs: defs(old),
        new_defs: defs(new),
        seen: HashSet::new(),
        found: Vec::new(),
    };
    let new_ops = by_name(new, "operations");
    let new_pushes = by_name(new, "pushes");
    let old_pushes = by_name(old, "pushes");
    let mut stable_pushes = Vec::new();
    for (name, old_op) in by_name(old, "operations") {
        if old_op.get("level").and_then(Value::as_str) != Some("stable") {
            continue;
        }
        let Some(new_op) = new_ops.iter().find(|(other, _)| *other == name).map(|(_, op)| *op) else {
            check.found.push(format!("{name}: the stable operation went away"));
            continue;
        };
        check.operation(name, old_op, new_op);
        for push in strings(old_op.get("pushes")) {
            stable_pushes.push(push);
        }
    }
    for push in stable_pushes {
        let old_payload = old_pushes.iter().find(|(name, _)| *name == push).map(|(_, p)| *p);
        let new_payload = new_pushes.iter().find(|(name, _)| *name == push).map(|(_, p)| *p);
        match (old_payload, new_payload) {
            (Some(old), Some(new)) => {
                let (old, new) = (&old["payload"], &new["payload"]);
                check.compare(old, new, Flow::Read, &format!("push {push}"));
            }
            (Some(_), None) => check
                .found
                .push(format!("push {push}: a stable operation's push went away")),
            _ => {}
        }
    }
    let new_codes: Vec<&str> = codes(new);
    for code in codes(old) {
        if !new_codes.contains(&code) {
            check.found.push(format!("error code {code}: it went away"));
        }
    }
    check.found.sort();
    check.found.dedup();
    check.found
}

struct Check<'a> {
    old_defs: &'a Map<String, Value>,
    new_defs: &'a Map<String, Value>,
    /// Pairs of definitions already compared in a flow, so a recursive type ends.
    seen: HashSet<(String, String, bool)>,
    found: Vec<String>,
}

impl Check<'_> {
    fn operation(&mut self, name: &str, old: &Value, new: &Value) {
        if new.get("level").and_then(Value::as_str) != Some("stable") {
            self.found.push(format!("{name}: it is no longer stable"));
        }
        if old.get("scope") != new.get("scope") {
            self.found.push(format!("{name}: its scope changed"));
        }
        let new_servers = strings(new.get("servers"));
        for server in strings(old.get("servers")) {
            if !new_servers.contains(&server) {
                self.found.push(format!("{name}: {server} no longer offers it"));
            }
        }
        let new_pushes = strings(new.get("pushes"));
        for push in strings(old.get("pushes")) {
            if !new_pushes.contains(&push) {
                self.found.push(format!("{name}: it no longer sends {push}"));
            }
        }
        self.compare(&old["args"], &new["args"], Flow::Sent, &format!("{name} args"));
        self.compare(&old["answer"], &new["answer"], Flow::Read, &format!("{name} answer"));
    }

    fn compare(&mut self, old: &Value, new: &Value, flow: Flow, at: &str) {
        if let (Some(old_ref), Some(new_ref)) = (ref_name(old), ref_name(new)) {
            let key = (old_ref.to_owned(), new_ref.to_owned(), flow == Flow::Sent);
            if !self.seen.insert(key) {
                return;
            }
        }
        let old = deref(old, self.old_defs);
        let new = deref(new, self.new_defs);
        self.types(&old, &new, flow, at);
        // A nullable `$ref` is `anyOf` [the `$ref`, null], and a plain nullable type is a list. `types` has compared
        // the nulls, so the rest compares what is left on each side.
        if let (old_value, new_value, true) = without_null(&old, &new) {
            self.compare(&old_value, &new_value, flow, at);
            return;
        }
        self.values(&old, &new, flow, at);
        self.properties(&old, &new, flow, at);
        if let (Some(old_items), Some(new_items)) = (old.get("items"), new.get("items")) {
            self.compare(old_items, new_items, flow, &format!("{at}[]"));
        }
        self.branches(&old, &new, flow, at);
    }

    fn types(&mut self, old: &Value, new: &Value, flow: Flow, at: &str) {
        let (old_types, new_types) = (types(old, self.old_defs), types(new, self.new_defs));
        if old_types.is_empty() || new_types.is_empty() {
            return;
        }
        let (wider, narrower, problem) = match flow {
            Flow::Sent => (&new_types, &old_types, "no longer accepts"),
            Flow::Read => (&old_types, &new_types, "can now send"),
        };
        for kind in narrower {
            let covered = wider.contains(kind) || (kind == "integer" && wider.iter().any(|w| w == "number"));
            if !covered {
                self.found.push(format!("{at}: {problem} type {kind}"));
            }
        }
    }

    fn values(&mut self, old: &Value, new: &Value, flow: Flow, at: &str) {
        let (Some(old_values), Some(new_values)) = (old.get("enum"), new.get("enum")) else {
            return;
        };
        let old_values = strings(Some(old_values));
        let new_values = strings(Some(new_values));
        match flow {
            Flow::Sent => {
                for value in &old_values {
                    if !new_values.contains(value) {
                        self.found.push(format!("{at}: no longer accepts {value}"));
                    }
                }
            }
            Flow::Read => {
                let open = old.get("x-nexus-open") == Some(&Value::Bool(true));
                if !open {
                    for value in &new_values {
                        if !old_values.contains(value) {
                            self.found.push(format!("{at}: a closed set gained {value}"));
                        }
                    }
                }
            }
        }
    }

    fn properties(&mut self, old: &Value, new: &Value, flow: Flow, at: &str) {
        let empty = Map::new();
        let old_props = old.get("properties").and_then(Value::as_object).unwrap_or(&empty);
        let new_props = new.get("properties").and_then(Value::as_object).unwrap_or(&empty);
        let old_required = strings(old.get("required"));
        let new_required = strings(new.get("required"));
        for (field, old_prop) in old_props {
            let here = format!("{at}.{field}");
            match new_props.get(field) {
                None => self.found.push(format!("{here}: the field went away")),
                Some(new_prop) => self.compare(old_prop, new_prop, flow, &here),
            }
        }
        match flow {
            Flow::Sent => {
                for field in &new_required {
                    if !old_required.contains(field) {
                        self.found.push(format!("{at}.{field}: older apps do not send it"));
                    }
                }
            }
            Flow::Read => {
                for field in &old_required {
                    if !new_required.contains(field) && new_props.contains_key(field.as_str()) {
                        self.found
                            .push(format!("{at}.{field}: older apps rely on it, and it became optional"));
                    }
                }
            }
        }
    }

    /// Union branches: matched by their `kind`, or by place when they have none.
    fn branches(&mut self, old: &Value, new: &Value, flow: Flow, at: &str) {
        for key in ["anyOf", "oneOf"] {
            let (Some(old_branches), Some(new_branches)) = (
                old.get(key).and_then(Value::as_array),
                new.get(key).and_then(Value::as_array),
            ) else {
                continue;
            };
            for (index, old_branch) in old_branches.iter().enumerate() {
                let old_kind = kind_const(&deref(old_branch, self.old_defs));
                let matched = match &old_kind {
                    Some(kind) => new_branches
                        .iter()
                        .find(|branch| kind_const(&deref(branch, self.new_defs)).as_ref() == Some(kind)),
                    None => new_branches.get(index),
                };
                let label = old_kind.unwrap_or_else(|| index.to_string());
                match matched {
                    Some(new_branch) => self.compare(old_branch, new_branch, flow, &format!("{at}<{label}>")),
                    None if flow == Flow::Sent => {
                        self.found.push(format!("{at}<{label}>: the form went away"));
                    }
                    None => {}
                }
            }
        }
    }
}

fn defs(protocol: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    protocol
        .get("$defs")
        .and_then(Value::as_object)
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

fn by_name<'a>(protocol: &'a Value, list: &str) -> Vec<(&'a str, &'a Value)> {
    protocol
        .get(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((entry.get("name")?.as_str()?, entry)))
        .collect()
}

fn codes(protocol: &Value) -> Vec<&str> {
    protocol
        .get("errorCodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("code")?.as_str())
        .collect()
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// The JSON types a schema allows, through a `$ref` and the members of a union. Empty when it does not say.
fn types(schema: &Value, defs: &Map<String, Value>) -> Vec<String> {
    let schema = deref(schema, defs);
    match schema.get("type") {
        Some(Value::String(one)) => return vec![one.clone()],
        Some(many) => return strings(Some(many)),
        None => {}
    }
    let mut found = Vec::new();
    for member in members(&schema) {
        let kinds = types(member, defs);
        if kinds.is_empty() {
            return Vec::new();
        }
        found.extend(kinds);
    }
    found
}

fn members(schema: &Value) -> impl Iterator<Item = &Value> {
    ["anyOf", "oneOf"]
        .into_iter()
        .filter_map(|key| schema.get(key)?.as_array())
        .flatten()
}

/// Both schemas with their `null` taken out, and whether either one had it.
fn without_null(old: &Value, new: &Value) -> (Value, Value, bool) {
    let (old_value, new_value) = (not_null(old), not_null(new));
    let changed = old_value.is_some() || new_value.is_some();
    (
        old_value.unwrap_or_else(|| old.clone()),
        new_value.unwrap_or_else(|| new.clone()),
        changed,
    )
}

/// The schema with `null` taken out. `None` when it does not allow `null`.
fn not_null(schema: &Value) -> Option<Value> {
    if let Some(kinds) = schema.get("type").and_then(Value::as_array) {
        let left: Vec<&Value> = kinds.iter().filter(|kind| *kind != "null").collect();
        if left.len() == kinds.len() || left.is_empty() {
            return None;
        }
        let mut value = schema.clone();
        value["type"] = serde_json::json!(left);
        return Some(value);
    }
    let is_null = |member: &Value| member.get("type").and_then(Value::as_str) == Some("null");
    for key in ["anyOf", "oneOf"] {
        let Some(all) = schema.get(key).and_then(Value::as_array) else {
            continue;
        };
        let left: Vec<&Value> = all.iter().filter(|member| !is_null(member)).collect();
        if left.len() == all.len() {
            continue;
        }
        if let [one] = left.as_slice() {
            return Some((*one).clone());
        }
        let mut value = schema.clone();
        value[key] = serde_json::json!(left);
        return Some(value);
    }
    None
}

fn ref_name(schema: &Value) -> Option<&str> {
    schema.get("$ref")?.as_str()?.strip_prefix("#/$defs/")
}

/// The schema a `$ref` points to, following a chain of them.
fn deref(schema: &Value, defs: &Map<String, Value>) -> Value {
    let mut current = schema.clone();
    for _ in 0..8 {
        let Some(name) = ref_name(&current) else {
            break;
        };
        match defs.get(name) {
            Some(found) => current = found.clone(),
            None => break,
        }
    }
    current
}
