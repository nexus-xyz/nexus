//! Review the complete chat allowlist, not the subset visible in the current connector.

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

    pub(super) fn draft(&self) -> Draft {
        Draft {
            enabled: self.enabled,
            operations: self.operations.clone(),
        }
    }

    /// Capture one immutable payload. A refresh invalidates the review, even if the selection still looks the same.
    pub(super) fn review(&self, draft: &Draft) -> Option<Review> {
        let mut body = json!({"enabled": draft.enabled});
        let changed = self.operations != draft.operations;
        if !changed && draft.enabled == self.enabled {
            return None;
        }
        if changed {
            body["operations"] = Value::Array(
                draft
                    .operations
                    .iter()
                    .map(|(connector, operation)| json!({"connector": connector, "operation": operation}))
                    .collect(),
            );
        }
        Some(Review {
            enabled: draft.enabled,
            expected: draft.operations.clone(),
            added: draft.operations.difference(&self.operations).cloned().collect(),
            removed: self.operations.difference(&draft.operations).cloned().collect(),
            body,
            tag: self.tag.clone(),
        })
    }
}

pub(super) struct Draft {
    pub(super) enabled: bool,
    operations: BTreeSet<Operation>,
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

impl Draft {
    pub(super) fn allows(&self, connector: &str, operation: &str) -> bool {
        self.operations.contains(&(connector.to_owned(), operation.to_owned()))
    }

    pub(super) fn additions<'a>(&'a self, saved: &'a ChatPolicy) -> impl Iterator<Item = &'a Operation> {
        self.operations.difference(&saved.operations)
    }

    pub(super) fn owner<'a>(&'a self, saved: &'a ChatPolicy) -> Option<&'a str> {
        let mut changes = self.operations.symmetric_difference(&saved.operations);
        let (name, _) = changes.next()?;
        changes.all(|(owner, _)| owner == name).then_some(name.as_str())
    }

    pub(super) fn remove_saved(&mut self, saved: &ChatPolicy, connector: &str, id: &str) {
        let key = (connector.to_owned(), id.to_owned());
        if saved.operations.contains(&key) {
            self.operations.remove(&key);
        }
    }

    pub(super) fn changed(&self, saved: &ChatPolicy) -> bool {
        self.operations != saved.operations || self.enabled != saved.enabled
    }

    pub(super) fn select(&mut self, connector: &str, ids: &[String], allow: bool, detail: &Value) -> bool {
        let listed = writes(connector, detail);
        if ids.is_empty() || ids.iter().any(|id| !listed.contains(id)) {
            return false;
        }
        for id in ids {
            let pair = (connector.to_owned(), id.clone());
            if allow {
                self.operations.insert(pair);
            } else {
                self.operations.remove(&pair);
            }
        }
        true
    }
}

pub(super) struct Review {
    pub(super) enabled: bool,
    expected: BTreeSet<Operation>,
    pub(super) added: Vec<Operation>,
    pub(super) removed: Vec<Operation>,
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

    fn policy() -> Value {
        json!({"enabled":false, "default":false, "changedBy":"admin", "operations":[
            {"connector":"archive", "operation":"old"}, {"connector":"files", "operation":"save"}
        ]})
    }

    #[test]
    fn a_switch_edit_preserves_the_allowlist_and_sends_no_metadata() {
        let saved = ChatPolicy::read(&policy(), Some("\"v2\"".into())).unwrap();
        let mut draft = saved.draft();
        assert!(saved.review(&draft).is_none());
        draft.enabled = true;
        let review = saved.review(&draft).unwrap();
        assert_eq!(review.tag, "\"v2\"");
        assert!(review.enabled && review.added.is_empty() && review.removed.is_empty());
        assert_eq!(review.body, json!({"enabled":true}));
    }

    #[test]
    fn a_review_names_only_selected_writes_without_granting_new_ones() {
        let saved = ChatPolicy::read(&policy(), Some("\"v2\"".into())).unwrap();
        let mut draft = saved.draft();
        let detail = json!({"name":"files", "operations":[
            {"name":"list", "effect":"read"}, {"name":"save", "effect":"mutate"},
            {"name":"rename", "effect":"mutate"}, {"name":"future", "effect":"mutate"}
        ]});
        assert!(!draft.select("archive", &["rename".into()], true, &detail));
        assert!(!draft.select("files", &["future".into(), "list".into()], true, &detail));
        assert!(!draft.select("files", &["absent".into()], true, &detail));
        assert!(draft.allows("files", "save"));
        assert!(draft.select("files", &["save".into()], false, &detail));
        assert!(draft.select("files", &["rename".into()], true, &detail));
        let review = saved.review(&draft).unwrap();
        assert_eq!(review.removed, [("files".into(), "save".into())]);
        assert_eq!(review.added, [("files".into(), "rename".into())]);
        assert_eq!(
            review.body,
            json!({"enabled":false, "operations":[
                {"connector":"archive", "operation":"old"}, {"connector":"files", "operation":"rename"}
            ]})
        );
    }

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
        for tag in [None, Some("*"), Some("W/\"abc\""), Some("\"a\", \"b\"")] {
            assert!(ChatPolicy::read(&policy(), tag.map(str::to_owned)).is_none());
        }
        let mut raw = policy();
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
