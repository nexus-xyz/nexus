//! Bind an organization chat switch change to the complete policy under review.

use super::*;
use std::collections::BTreeSet;

type Operation = (String, String);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ChatPolicy {
    pub(super) enabled: bool,
    pub(super) default: bool,
    pub(super) operations: BTreeSet<Operation>,
    tag: String,
}

/// Never send a wildcard, weak validator or list of validators as the reviewed version.
fn strong(tag: &str) -> bool {
    tag.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .is_some_and(|opaque| opaque.bytes().all(|byte| byte == b'!' || (0x23..=0x7e).contains(&byte)))
}

fn identifier(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    (!name.is_empty() && name.trim() == name && !name.contains(char::is_control)).then(|| name.to_owned())
}

impl ChatPolicy {
    fn read_operations(value: &Value) -> Option<BTreeSet<Operation>> {
        let mut operations = BTreeSet::new();
        for item in value.get("operations")?.as_array()? {
            let pair = (identifier(item.get("connector")?)?, identifier(item.get("operation")?)?);
            if !operations.insert(pair) {
                return None;
            }
        }
        Some(operations)
    }

    /// An incomplete response can show the switch, but cannot authorize an edit.
    pub(super) fn read(value: &Value, tag: Option<String>) -> Option<Self> {
        Some(Self {
            enabled: value.get("enabled")?.as_bool()?,
            default: value.get("default")?.as_bool()?,
            operations: Self::read_operations(value)?,
            tag: tag.filter(|tag| strong(tag))?,
        })
    }

    pub(super) fn allows(&self, connector: &str, operation: &str) -> bool {
        self.operations.contains(&(connector.to_owned(), operation.to_owned()))
    }

    pub(super) fn review_switch(&self) -> Review {
        Review {
            enabled: !self.enabled,
            expected: self.operations.clone(),
            body: json!({"enabled": !self.enabled}),
            tag: self.tag.clone(),
        }
    }
}

/// Only a current detail can identify a write. Duplicate names can have conflicting effects.
pub(super) fn writes(connector: &str, detail: &Value) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut writes = BTreeSet::new();
    if detail["name"].as_str() != Some(connector) {
        return writes;
    }
    for item in list(detail, "operations") {
        let Some(id) = identifier(&item["name"]) else { continue };
        if !seen.insert(id.clone()) {
            writes.remove(&id);
        } else if item["effect"] == "mutate" {
            writes.insert(id);
        }
    }
    writes
}

pub(super) struct Review {
    pub(super) enabled: bool,
    expected: BTreeSet<Operation>,
    pub(super) body: Value,
    pub(super) tag: String,
}

impl Review {
    pub(super) fn confirmed(&self, value: &Value) -> bool {
        value["enabled"] == self.enabled
            && value["default"] == false
            && ChatPolicy::read_operations(value).as_ref() == Some(&self.expected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn duplicate_or_malformed_writes_never_offer_a_switch() {
        let detail = json!({"name":"files", "operations":[
            {"name":"save", "effect":"read"}, {"name":"save", "effect":"mutate"},
            {"name":" ", "effect":"mutate"}, {"name":"edit", "effect":"mutate"}
        ]});
        assert_eq!(writes("files", &detail), BTreeSet::from([String::from("edit")]));
        assert!(writes("another", &detail).is_empty());
    }

    #[test]
    fn incomplete_or_unversioned_policy_cannot_authorize_a_replacement() {
        let mut raw = json!({"enabled":false,"default":false,"operations":[]});
        for tag in [None, Some("*"), Some("W/\"abc\""), Some("\"a\", \"b\"")] {
            assert!(ChatPolicy::read(&raw, tag.map(str::to_owned)).is_none());
        }
        for entries in [
            Value::Null,
            json!([{}]),
            json!([{"connector":"files", "operation":" "}]),
        ] {
            raw["operations"] = entries;
            assert!(ChatPolicy::read(&raw, Some("\"v2\"".into())).is_none());
        }
    }
}
