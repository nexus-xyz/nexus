//! Gateway's model-provider routes: the providers an organization can use and the keys it stored for them.
//!
//! Each path is named once here. The caller sends the call with its own transport and reads the answer as it always
//! did. A provider's id goes into the path as it is, as the providers page always sent it.

use serde_json::Value;

/// Read provider access for the caller in the given team.
pub async fn list(client: &crate::Client, team: Option<String>) -> crate::Result<Value> {
    let headers: Vec<_> = team.into_iter().map(|team| ("x-nexus-team".into(), team)).collect();
    client.call_with(crate::Method::GET, PROVIDERS, &headers, None).await
}

/// `GET`: the providers Gateway knows.
pub const PROVIDERS: &str = "/v1/providers";
/// `GET`: the organization's stored provider keys. `POST`: add one (`provider`, `key`), which also replaces a stored one.
pub const KEYS: &str = "/v1/keys/providers";

/// `POST`: replace a rejected key (`key`).
pub fn replace_key(provider: &str) -> String {
    format!("{KEYS}/{provider}/replace")
}

/// `POST`: remove a stored key.
pub fn remove_key(provider: &str) -> String {
    format!("{KEYS}/{provider}/remove")
}

#[cfg(test)]
#[path = "providers_tests.rs"]
mod tests;
