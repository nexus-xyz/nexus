//! The fake's sign-in list keeps Gateway's shape: each entry has the keys of its kind in the client's fixture.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{Conversations, list_of};

const FIXTURE: &str = include_str!("../../nexus-client/tests/fixtures/bot_conversation/plan_sign_ins.json");

/// The keys of `value`'s object.
fn keys(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

/// The keys each kind of entry may have, from every entry of that kind.
fn keys_by_kind(list: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut kinds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in list["entries"].as_array().into_iter().flatten() {
        let kind = entry["kind"].as_str().unwrap_or_default().to_string();
        kinds.entry(kind).or_default().extend(keys(entry));
    }
    kinds
}

#[test]
fn the_fakes_sign_in_list_has_the_keys_of_gateways_fixture() {
    let Ok(fixture) = serde_json::from_str::<Value>(FIXTURE) else {
        panic!("the fixture is JSON");
    };
    let conversations = Conversations {
        waiting: [
            ("bot_new".to_string(), None),
            (
                "bot_reserved".to_string(),
                Some((2, "cm_2".to_string(), "c_0".to_string())),
            ),
        ]
        .into_iter()
        .collect(),
        legacy_waiting: true,
        workers: vec![("bot_reserved".into(), "cm_w".into())],
        ..Default::default()
    };
    let fake = list_of(&conversations);
    assert_eq!(keys(&fake), keys(&fixture), "the list's own keys");
    // Gateway sends every key of an entry, null when it has no value yet: each of the fake's entries has them all.
    let allowed = keys_by_kind(&fixture);
    for entry in fake["entries"].as_array().into_iter().flatten() {
        let kind = entry["kind"].as_str().unwrap_or_default();
        let Some(known) = allowed.get(kind) else {
            panic!("the fixture has no {kind} entry");
        };
        assert_eq!(&keys(entry), known, "{kind}: the fake's keys are Gateway's");
    }
}
