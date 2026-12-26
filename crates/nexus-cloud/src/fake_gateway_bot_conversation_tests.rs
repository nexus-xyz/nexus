//! The fake keeps Gateway's shapes: a sign-in's body is `{accountId}` only, and each entry of the sign-in list has the
//! keys of its kind in the client's fixture.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Conversations, list_of, sign_in_account};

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
fn a_sign_in_takes_only_an_account_and_refuses_other_fields_as_gateway_does() {
    assert_eq!(sign_in_account(&json!({ "accountId": "c_0" })), Ok("c_0".to_string()));
    // Gateway's `only(…, &["accountId"], "a sign-in is { accountId }")`: a 400 that names the field.
    let Err((status, refused)) = sign_in_account(&json!({ "computerId": "pc_1", "accountId": "c_0" })) else {
        panic!("a computerId is refused");
    };
    assert_eq!(status, 400);
    assert_eq!(refused["error"]["code"], "invalid_request");
    assert_eq!(
        refused["error"]["message"],
        "unknown field computerId: a sign-in is { accountId }"
    );
    let Err((status, _)) = sign_in_account(&json!({})) else {
        panic!("an account is required");
    };
    assert_eq!(status, 400);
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
