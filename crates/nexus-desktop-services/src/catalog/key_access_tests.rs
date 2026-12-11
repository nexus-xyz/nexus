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
    for policy in [json!("own_key_or_nexus"), Value::Null] {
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
    assert_eq!(
        KeyAccess::from_json(&json!({"funding_policy": "future_policy"})),
        KeyAccess::Unknown
    );
}

fn required(scope: KeyScope, problem: KeyProblem) -> KeyAccess {
    KeyAccess::Required(KeyRequirement { scope, problem })
}

#[test]
fn an_omitted_caller_key_uses_only_an_enabled_organization_key() {
    for policy in ["scoped_key_only", "organization_key_only"] {
        for enabled in [None, Some(true), Some(false)] {
            for byok in [true, false] {
                for key in ["valid", "none", "rejected"] {
                    let provider = json!({"funding_policy": policy, "enabled": enabled, "byok": byok, "key": key});
                    let access = KeyAccess::from_json(&provider);
                    assert_eq!(
                        access == KeyAccess::Usable,
                        policy == "organization_key_only" && enabled == Some(true) && byok && key == "valid"
                    );
                }
            }
        }
        let disabled = json!({"funding_policy": policy, "enabled": false, "caller_key": "usable"});
        assert!(KeyAccess::from_json(&disabled).requirement().is_some());
    }
}
