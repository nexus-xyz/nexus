//! The OS credential store: Keychain (macOS), Credential Manager (Windows), Secret Service (Linux).
//!
//! The API of keyring 4.2's `v1` feature, which callers use as `keyring`. The first [`Entry::new`] or
//! [`Entry::store_status`] call sets keyring-core's default store, as keyring 4.2 does.

use std::sync::LazyLock;

pub use keyring_core::{Error, Result};

/// A named entry in the OS credential store.
pub struct Entry {
    inner: keyring_core::Entry,
}

impl Entry {
    /// An entry in the OS credential store. Fails with [`Error::NoDefaultStore`] when the store could not be set up:
    /// [`Entry::store_status`] says why.
    pub fn new(service: &str, username: &str) -> Result<Self> {
        if STORE.is_err() {
            return Err(Error::NoDefaultStore);
        }
        keyring_core::Entry::new(service, username).map(|inner| Self { inner })
    }

    /// The result of setting up the OS credential store, which the first call does.
    pub fn store_status() -> &'static Result<()> {
        &STORE
    }

    pub fn set_password(&self, password: &str) -> Result<()> {
        self.inner.set_password(password)
    }

    pub fn set_secret(&self, secret: &[u8]) -> Result<()> {
        self.inner.set_secret(secret)
    }

    pub fn get_password(&self) -> Result<String> {
        self.inner.get_password()
    }

    pub fn get_secret(&self) -> Result<Vec<u8>> {
        self.inner.get_secret()
    }

    pub fn delete_credential(&self) -> Result<()> {
        self.inner.delete_credential()
    }
}

static STORE: LazyLock<Result<()>> = LazyLock::new(set_store);

#[cfg(target_os = "macos")]
fn set_store() -> Result<()> {
    keyring_core::set_default_store(apple_native_keyring_store::keychain::Store::new()?);
    Ok(())
}

#[cfg(target_os = "windows")]
fn set_store() -> Result<()> {
    keyring_core::set_default_store(windows_native_keyring_store::Store::new()?);
    Ok(())
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
fn set_store() -> Result<()> {
    keyring_core::set_default_store(zbus_secret_service_keyring_store::Store::new()?);
    Ok(())
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    all(unix, not(any(target_os = "ios", target_os = "android")))
)))]
fn set_store() -> Result<()> {
    Err(Error::Invalid(
        "platform".to_string(),
        "must be macOS, Windows, or a non-iOS, non-Android *nix variant".to_string(),
    ))
}
