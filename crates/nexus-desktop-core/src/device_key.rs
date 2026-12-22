//! This computer's device key: the X25519 and Ed25519 pairs of `nexus_client::e2e::DeviceKey`, kept in the OS keychain
//! next to the sign-in (src/secrets.rs), one entry per Gateway. Settings › Devices makes it; this module reads it.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nexus_client::e2e::{self, DEVICE_SECRET_LEN, DeviceKey};
use zeroize::Zeroizing;

use crate::secrets::Vault;

/// The keychain account of `gateway`'s device key, beside its sign-in (whose account is the URL itself).
pub fn account(gateway: &str) -> String {
    format!("{gateway}#e2e-device")
}

/// The key's fingerprint, as Gateway names the device in a remote server's setup.
pub fn fingerprint(device: &DeviceKey) -> String {
    e2e::b64u(&device.fingerprint())
}

/// The stored key, if any. An entry that is not a key (edited by hand) reads as an error, and so does a keychain
/// failure: neither is a computer without a key.
pub fn stored_key_strict(vault: &Vault, gateway: &str) -> Result<Option<DeviceKey>, String> {
    let Some(text) = vault.try_get(&account(gateway))?.map(Zeroizing::new) else {
        return Ok(None);
    };
    let bytes = Zeroizing::new(URL_SAFE_NO_PAD.decode(text.as_bytes()).unwrap_or_default());
    let secret: &[u8; DEVICE_SECRET_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "The keychain holds a device key Nexus cannot read.".to_string())?;
    Ok(Some(DeviceKey::from_secret_bytes(secret)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATEWAY: &str = "http://127.0.0.1:8787";

    #[test]
    fn the_stored_key_reads_back() {
        let vault = Vault::Memory(Default::default());
        assert!(stored_key_strict(&vault, GATEWAY).expect("read").is_none());
        let made = DeviceKey::generate();
        vault
            .set(&account(GATEWAY), &e2e::b64u(&made.secret_bytes()[..]))
            .expect("set");
        let read = stored_key_strict(&vault, GATEWAY).expect("read").expect("a key");
        assert_eq!(fingerprint(&read), fingerprint(&made));
        assert!(vault.get(GATEWAY).is_none(), "the sign-in's entry is untouched");
    }

    #[test]
    fn an_unreadable_entry_is_an_error_not_a_missing_key() {
        let vault = Vault::Memory(Default::default());
        vault.set(&account(GATEWAY), "not a key").expect("set");
        assert!(stored_key_strict(&vault, GATEWAY).is_err());
        assert_eq!(vault.get(&account(GATEWAY)).as_deref(), Some("not a key"));
    }
}
