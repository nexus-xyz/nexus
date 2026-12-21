//! A device's keys: the X25519 and Ed25519 pairs that sign-in registers with Gateway, what they sign, and how a person
//! recognizes them. Keychain storage lives in the callers.
//!
//! - **Signatures**: Ed25519 over the colon-separated text Gateway verifies: [`revocation_message`]. No field can hold a
//!   `:`.
//! - **Fingerprints**: the SHA-256 of [`FINGERPRINT_LABEL`], the X25519 key and the Ed25519 key, each length-prefixed: its
//!   byte length as 2 big-endian bytes, then the bytes. [`short_code`] is its first 10 bytes in base32.
//! - **Secrets** (both private keys) are wiped from memory on drop. Ed25519 signs through `ring`, whose key pair is made
//!   for each signature and not wiped.
//!
//! `tests/e2e-vectors.json` pins every byte of these formats. The kit checks against it too.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use curve25519_dalek::MontgomeryPoint;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use zeroize::Zeroizing;

/// The first field a device's fingerprint hashes.
pub const FINGERPRINT_LABEL: &str = "nexus-holder-fingerprint-v1";

const KEY_LEN: usize = 32;
/// A device's stored secret: its X25519 private key, then its Ed25519 seed.
pub const DEVICE_SECRET_LEN: usize = 2 * KEY_LEN;
/// An Ed25519 signature.
pub const SIGNATURE_LEN: usize = 64;
/// The fingerprint bytes a short code carries: 10 bytes, 16 base32 characters.
const SHORT_CODE_BYTES: usize = 10;
const MAX_DEVICE_ID_LEN: usize = 128;

/// Why a device key step failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum E2eError {
    /// A device id is not 1 to 128 of `A-Z a-z 0-9 _ -`.
    Field,
}

impl std::fmt::Display for E2eError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            E2eError::Field => "a device id is not in the form the signed text binds",
        })
    }
}

impl std::error::Error for E2eError {}

/// This device's two key pairs, made on the device: X25519 receives encrypted data, Ed25519 signs. The private keys are
/// wiped from memory on drop.
pub struct DeviceKey {
    secret: Zeroizing<[u8; KEY_LEN]>,
    public: [u8; KEY_LEN],
    signing_seed: Zeroizing<[u8; KEY_LEN]>,
    signing_public: [u8; KEY_LEN],
}

impl DeviceKey {
    /// Panics only if the OS cannot give randomness, as RustCrypto's own `generate()` does.
    pub fn generate() -> DeviceKey {
        let mut secret = Zeroizing::new([0u8; DEVICE_SECRET_LEN]);
        getrandom::fill(&mut secret[..]).expect("the operating system's random source");
        DeviceKey::from_secret_bytes(&secret)
    }

    /// A stored device: the X25519 private key (RFC 7748's 32 bytes), then the Ed25519 seed (RFC 8032's 32-byte private
    /// key). [`DeviceKey::secret_bytes`] writes them.
    pub fn from_secret_bytes(bytes: &[u8; DEVICE_SECRET_LEN]) -> DeviceKey {
        let (x25519, ed25519) = bytes.split_at(KEY_LEN);
        let mut secret = Zeroizing::new([0u8; KEY_LEN]);
        secret.copy_from_slice(x25519);
        let mut signing_seed = Zeroizing::new([0u8; KEY_LEN]);
        signing_seed.copy_from_slice(ed25519);
        let mut device = DeviceKey {
            public: MontgomeryPoint::mul_base_clamped(*secret).to_bytes(),
            secret,
            signing_seed,
            signing_public: [0; KEY_LEN],
        };
        let signing_public = device.signing_pair().public_key().as_ref().to_vec();
        device.signing_public.copy_from_slice(&signing_public);
        device
    }

    /// The bytes [`DeviceKey::from_secret_bytes`] reads, for the keychain.
    pub fn secret_bytes(&self) -> Zeroizing<[u8; DEVICE_SECRET_LEN]> {
        let mut bytes = Zeroizing::new([0u8; DEVICE_SECRET_LEN]);
        bytes[..KEY_LEN].copy_from_slice(&self.secret[..]);
        bytes[KEY_LEN..].copy_from_slice(&self.signing_seed[..]);
        bytes
    }

    /// The X25519 public key: 32 bytes. Gateway's device registration takes it.
    pub fn encryption_key(&self) -> [u8; KEY_LEN] {
        self.public
    }

    /// The Ed25519 key that verifies this device's signatures: 32 bytes.
    pub fn signing_key(&self) -> [u8; KEY_LEN] {
        self.signing_public
    }

    /// This device's fingerprint.
    pub fn fingerprint(&self) -> [u8; KEY_LEN] {
        fingerprint(&self.encryption_key(), Some(&self.signing_key()))
    }

    /// The Ed25519 signature over `message`: a [`revocation_message`].
    pub fn sign(&self, message: &str) -> [u8; SIGNATURE_LEN] {
        let mut signature = [0u8; SIGNATURE_LEN];
        signature.copy_from_slice(self.signing_pair().sign(message.as_bytes()).as_ref());
        signature
    }

    fn signing_pair(&self) -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&self.signing_seed[..]).expect("any 32 bytes are an Ed25519 seed")
    }
}

/// A device's fingerprint: the SHA-256 of [`FINGERPRINT_LABEL`], its X25519 key and its Ed25519 key, each
/// length-prefixed. A row with no Ed25519 key passes `None`, and that field is empty.
pub fn fingerprint(encryption_key: &[u8; KEY_LEN], signing_key: Option<&[u8; KEY_LEN]>) -> [u8; KEY_LEN] {
    let signing: &[u8] = signing_key.map_or(&[], |key| &key[..]);
    let bytes = length_prefixed(&[FINGERPRINT_LABEL.as_bytes(), encryption_key, signing]);
    let mut digest = [0u8; KEY_LEN];
    digest.copy_from_slice(ring::digest::digest(&ring::digest::SHA256, &bytes).as_ref());
    digest
}

/// The code a terminal shows instead of a QR code: the fingerprint's first 10 bytes as 16 base32 characters
/// (RFC 4648's upper-case alphabet, no padding).
pub fn short_code(fingerprint: &[u8; KEY_LEN]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let bits = fingerprint[..SHORT_CODE_BYTES]
        .iter()
        .fold(0u128, |bits, byte| (bits << 8) | u128::from(*byte));
    (0..16)
        .rev()
        .map(|place| char::from(ALPHABET[((bits >> (5 * place)) & 31) as usize]))
        .collect()
}

/// Whether `signature` is `signing_key`'s Ed25519 signature over `message`, as Gateway checks it.
pub fn verify(signing_key: &[u8; KEY_LEN], message: &str, signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ED25519, signing_key)
        .verify(message.as_bytes(), signature)
        .is_ok()
}

/// Bytes as Gateway reads and stores them: base64url without padding. Keys and signatures travel this way.
pub fn b64u(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// What a revoker signs: Gateway's `revocation_message`, `nexus-device-revoke:v1:{deviceId}`.
pub fn revocation_message(device_id: &str) -> Result<String, E2eError> {
    check_device_id(device_id)?;
    Ok(format!("nexus-device-revoke:v1:{device_id}"))
}

/// Each field as its length in 2 big-endian bytes, then its bytes. Every caller's fields are checked to be short.
fn length_prefixed(fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fields.iter().map(|field| 2 + field.len()).sum());
    for field in fields {
        let len = u16::try_from(field.len()).expect("a bound field is under 64 KiB");
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

/// A device id as Gateway mints it (`dev_…`): 1 to 128 of `A-Z a-z 0-9 _ -`, so it holds no `:`.
fn check_device_id(id: &str) -> Result<(), E2eError> {
    let fits = (1..=MAX_DEVICE_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if fits { Ok(()) } else { Err(E2eError::Field) }
}

#[cfg(test)]
mod tests;
