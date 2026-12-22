//! The wire-rule lint: checks `protocol.json` against the rules in [`crate::wire`], so a Rust shape cannot leak into
//! the public schema. Each finding names where it is and which rule it breaks.

use serde_json::{Map, Value};

use crate::wire::MAX_SAFE_INTEGER;

/// Definitions whose shapes differ by their keys, not by `kind`: the envelope, as in version 1.
const KEYED_UNIONS: &[&str] = &["ClientFrame", "ServerFrame"];

/// Definitions whose numeric `id` is a call's number on one connection, not an entity's id.
const CALL_NUMBERS: &[&str] = &["Call", "ServerFrame"];

/// Definitions whose `at` is a place in a byte stream, not a time.
const BYTE_CURSORS: &[&str] = &["TerminalOutput"];

/// Formats of whole numbers that always stay below 2^53.
const SMALL_FORMATS: &[&str] = &["uint8", "int8", "uint16", "int16", "uint32", "int32"];

/// Every place `protocol` breaks a wire rule, as `"<where>: <rule>"`.
pub fn lint(protocol: &Value) -> Vec<String> {
    let mut findings = Vec::new();
    let empty = Map::new();
    let defs = protocol.get("$defs").and_then(Value::as_object).unwrap_or(&empty);
    for (name, schema) in defs {
        let mut ctx = Ctx {
            defs,
            def: name,
            findings: &mut findings,
        };
        ctx.walk(schema, &format!("$defs/{name}"));
    }
    findings
}

struct Ctx<'a> {
    defs: &'a Map<String, Value>,
    def: &'a str,
    findings: &'a mut Vec<String>,
}

impl Ctx<'_> {
    fn walk(&mut self, schema: &Value, at: &str) {
        let Some(object) = schema.as_object() else {
            return;
        };
        self.whole_number(object, at);
        self.open_enum(object, at);
        self.union(object, at);
        if let Some(properties) = object.get("properties").and_then(Value::as_object) {
            for (field, property) in properties {
                let here = format!("{at}.{field}");
                self.field(field, property, &here);
                self.walk(property, &here);
            }
        }
        for key in ["items", "additionalProperties"] {
            if let Some(inner) = object.get(key) {
                self.walk(inner, &format!("{at}[]"));
            }
        }
        for key in ["anyOf", "oneOf", "allOf"] {
            for (index, branch) in object
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                self.walk(branch, &format!("{at}/{key}/{index}"));
            }
        }
    }

    fn whole_number(&mut self, object: &Map<String, Value>, at: &str) {
        if !has_type(object, "integer") {
            return;
        }
        let small = object
            .get("format")
            .and_then(Value::as_str)
            .is_some_and(|format| SMALL_FORMATS.contains(&format));
        let bounded = object
            .get("maximum")
            .and_then(Value::as_u64)
            .is_some_and(|max| max <= MAX_SAFE_INTEGER);
        if !small && !bounded {
            self.findings
                .push(format!("{at}: a whole number needs a maximum at or below 2^53 - 1"));
        }
    }

    fn open_enum(&mut self, object: &Map<String, Value>, at: &str) {
        if object.get("enum").is_none() {
            return;
        }
        if !has_type(object, "string") {
            self.findings.push(format!("{at}: an enum is a set of strings"));
        }
        if object.get("x-nexus-open") != Some(&Value::Bool(true)) {
            self.findings.push(format!(
                "{at}: an enum keeps unknown values (declare it with open_enum!)"
            ));
        }
    }

    fn union(&mut self, object: &Map<String, Value>, at: &str) {
        if KEYED_UNIONS.contains(&self.def) {
            return;
        }
        for key in ["anyOf", "oneOf"] {
            let Some(branches) = object.get(key).and_then(Value::as_array) else {
                continue;
            };
            let real: Vec<&Value> = branches.iter().filter(|branch| !is_null(branch)).collect();
            if real.len() < 2 {
                continue;
            }
            for branch in real {
                if self.kind_const(branch).is_none() {
                    self.findings
                        .push(format!("{at}: each branch of a union carries a `kind` tag"));
                    return;
                }
            }
        }
    }

    fn field(&mut self, field: &str, property: &Value, at: &str) {
        let is_id = field == "id" || field.ends_with("Id");
        if is_id && !CALL_NUMBERS.contains(&self.def) && !self.allows(property, "string") {
            self.findings.push(format!("{at}: an id is a string"));
        }
        let is_time = field == "at" || field == "now" || field.ends_with("At");
        let is_cursor = field == "at" && BYTE_CURSORS.contains(&self.def);
        if is_time && !is_cursor && !self.is_time(property) {
            self.findings
                .push(format!("{at}: a time is an RFC 3339 string (wire::Time)"));
        }
    }

    fn deref(&self, schema: &Value) -> Value {
        let mut current = schema.clone();
        for _ in 0..8 {
            let Some(target) = current.get("$ref").and_then(Value::as_str) else {
                break;
            };
            let name = target.trim_start_matches("#/$defs/");
            match self.defs.get(name) {
                Some(found) => current = found.clone(),
                None => break,
            }
        }
        current
    }

    /// Whether the schema, or one of its non-null branches, has this type.
    fn allows(&self, schema: &Value, kind: &str) -> bool {
        let schema = self.deref(schema);
        let object = schema.as_object();
        if object.is_some_and(|object| has_type(object, kind)) {
            return true;
        }
        let branches = object
            .and_then(|object| object.get("anyOf").or_else(|| object.get("oneOf")))
            .and_then(Value::as_array);
        branches.is_some_and(|branches| {
            branches
                .iter()
                .filter(|branch| !is_null(branch))
                .all(|branch| self.allows(branch, kind))
        })
    }

    fn is_time(&self, schema: &Value) -> bool {
        let schema = self.deref(schema);
        if schema.get("format").and_then(Value::as_str) == Some("date-time") {
            return true;
        }
        let branches = schema
            .get("anyOf")
            .or_else(|| schema.get("oneOf"))
            .and_then(Value::as_array);
        branches.is_some_and(|branches| {
            let real: Vec<&Value> = branches.iter().filter(|branch| !is_null(branch)).collect();
            !real.is_empty() && real.iter().all(|branch| self.is_time(branch))
        })
    }

    fn kind_const(&self, branch: &Value) -> Option<String> {
        kind_const(&self.deref(branch))
    }
}

/// The `kind` a union branch fixes, if it fixes one.
pub(crate) fn kind_const(branch: &Value) -> Option<String> {
    let kind = branch.get("properties")?.get("kind")?;
    if let Some(value) = kind.get("const").and_then(Value::as_str) {
        return Some(value.to_owned());
    }
    match kind.get("enum").and_then(Value::as_array).map(Vec::as_slice) {
        Some([only]) => only.as_str().map(str::to_owned),
        _ => None,
    }
}

fn has_type(object: &Map<String, Value>, kind: &str) -> bool {
    match object.get("type") {
        Some(Value::String(one)) => one == kind,
        Some(Value::Array(many)) => many.iter().any(|one| one.as_str() == Some(kind)),
        _ => false,
    }
}

fn is_null(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("null")
}
