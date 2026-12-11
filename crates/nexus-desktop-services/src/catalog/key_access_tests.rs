use super::*;
use serde_json::json;

#[test]
fn key_only_policies_require_a_usable_caller_key() {
    for (policy, scope) in [
        ("scoped_key_only", KeyScope::Scoped),
        ("organization_key_only", KeyScope::Organization),
    ] {
        for (wire, expected) in [
            ("usable", KeyAccess::Usable),
            ("rejected", required(scope, KeyProblem::Rejected)),
            ("none", required(scope, KeyProblem::NoKey)),
            ("invalid_team", required(scope, KeyProblem::InvalidTeam)),
            ("lookup_failed", required(scope, KeyProblem::LookupFailed)),
            ("future_key_status", required(scope, KeyProblem::Unknown)),
        ] {
            let provider = json!({"funding_policy": policy, "caller_key": wire, "key": "valid", "byok": true});
            assert_eq!(KeyAccess::from_json(&provider), expected, "{policy} / {wire}");
        }
        assert_eq!(
            KeyAccess::from_json(&json!({"funding_policy": policy})),
            required(scope, KeyProblem::Unknown)
        );
    }
}

#[test]
fn legacy_funding_ignores_caller_key_status() {
    for policy in [json!("own_key_or_nexus"), json!("future_policy"), Value::Null] {
        for status in [
            "usable",
            "rejected",
            "none",
            "invalid_team",
            "lookup_failed",
            "future_key_status",
        ] {
            assert_eq!(
                KeyAccess::from_json(&json!({"funding_policy": policy, "caller_key": status})),
                KeyAccess::Legacy
            );
        }
    }
    assert_eq!(KeyAccess::from_json(&json!({"caller_key": "none"})), KeyAccess::Legacy);
}

fn required(scope: KeyScope, problem: KeyProblem) -> KeyAccess {
    KeyAccess::Required(KeyRequirement { scope, problem })
}
