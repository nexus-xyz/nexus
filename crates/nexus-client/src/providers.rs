//! Gateway's model-provider routes: the providers an organization can use and the keys it stored for them.
//!
//! Each path is named once here. The caller sends the call with its own transport and reads the answer as it always
//! did. A provider's id goes into the path as it is, as the providers page always sent it.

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
