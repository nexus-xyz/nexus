//! The accounts a person can switch to, and the organization's settings with the rules that every client reads from
//! them.

use serde_json::Value;

use crate::Result;
use crate::http::{Http, Method, call};

/// `GET`: the person's accounts, their own and each company they are in.
pub const ORGS: &str = "/v1/orgs";
/// `GET`: the organization's settings.
pub const SETTINGS: &str = "/v1/orgs/settings";

/// The person's accounts, as `{"orgs": [{"id": ..., "slug": ..., "name": ...}]}`.
pub async fn list<H: Http>(http: &H) -> Result<Value> {
    call(http, Method::GET, ORGS, None).await
}

/// The organization's settings, as `{"webSearch.engine": ..., ...}`.
pub async fn settings<H: Http>(http: &H) -> Result<Value> {
    call(http, Method::GET, SETTINGS, None).await
}

/// Gateway's offer rule (`webSearchOffered`): the organization's `webSearch.engine` is `borrowed`, and nothing holds
/// search back ([`web_search_held_back`]). `settings` is `GET /v1/orgs/settings`.
pub fn web_search_offered(settings: &Value) -> bool {
    settings.get("webSearch.engine").and_then(Value::as_str) == Some("borrowed") && !web_search_held_back(settings)
}

/// Whether zero data retention or a domain list is set (`webSearchHeldBack`): Gateway cannot apply them yet, so no
/// search runs.
pub fn web_search_held_back(settings: &Value) -> bool {
    let listed = |name: &str| {
        settings
            .pointer(&format!("/webSearch.domains/{name}"))
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    };
    settings.get("webSearch.requireZdr").and_then(Value::as_bool) == Some(true) || listed("allow") || listed("deny")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn offers_web_search_when_the_engine_is_borrowed() {
        assert!(web_search_offered(&json!({ "webSearch.engine": "borrowed" })));
        assert!(web_search_offered(&json!({
            "webSearch.engine": "borrowed",
            "webSearch.domains": { "allow": [], "deny": [] },
            "webSearch.requireZdr": false,
        })));
    }

    #[test]
    fn does_not_offer_it_when_the_engine_is_off_or_the_setting_is_missing() {
        assert!(!web_search_offered(&json!({ "webSearch.engine": "off" })));
        assert!(!web_search_offered(&json!({})));
    }

    #[test]
    fn does_not_offer_it_while_an_allow_or_deny_domain_list_is_set() {
        assert!(!web_search_offered(&json!({
            "webSearch.engine": "borrowed",
            "webSearch.domains": { "allow": ["nexus.xyz"], "deny": [] },
        })));
        assert!(!web_search_offered(&json!({
            "webSearch.engine": "borrowed",
            "webSearch.domains": { "allow": [], "deny": ["example.com"] },
        })));
    }

    #[test]
    fn does_not_offer_it_while_require_zdr_is_set() {
        assert!(!web_search_offered(
            &json!({ "webSearch.engine": "borrowed", "webSearch.requireZdr": true })
        ));
    }
}
