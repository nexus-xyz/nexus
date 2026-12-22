use super::*;
use serde::Deserialize;

const DEVICE: &str = "dev_7Kx3mQ9pL2vN8rT4wY6zA1";

/// The fields of the shared vectors that a device key still answers for.
#[derive(Deserialize)]
struct Vectors {
    labels: Labels,
    devices: Vec<DeviceVector>,
    signer_secret: String,
    revocations: Vec<RevocationVector>,
}

#[derive(Deserialize)]
struct Labels {
    fingerprint: String,
}

#[derive(Deserialize)]
struct DeviceVector {
    secret: String,
    encryption_key: String,
    signing_key: String,
    encryption_key_b64u: String,
    signing_key_b64u: String,
    fingerprint: String,
    short_code: String,
}

#[derive(Deserialize)]
struct RevocationVector {
    device_id: String,
    message: String,
    signature: String,
}

fn vectors() -> Vectors {
    serde_json::from_str(include_str!("../../tests/e2e-vectors.json")).expect("e2e-vectors.json parses")
}

fn bytes(text: &str) -> Vec<u8> {
    hex::decode(text).expect("hex")
}

fn array<const N: usize>(text: &str) -> [u8; N] {
    bytes(text).try_into().expect("length")
}

fn flipped(data: &[u8], bit: usize) -> Vec<u8> {
    let mut out = data.to_vec();
    out[bit / 8] ^= 1 << (bit % 8);
    out
}

#[test]
fn devices_keys_and_fingerprints_match_the_vectors() {
    let v = vectors();
    assert_eq!(v.labels.fingerprint, FINGERPRINT_LABEL);
    assert!(!v.devices.is_empty());
    for d in v.devices {
        let device = DeviceKey::from_secret_bytes(&array(&d.secret));
        assert_eq!(hex::encode(*device.secret_bytes()), d.secret);
        assert_eq!(hex::encode(device.encryption_key()), d.encryption_key);
        assert_eq!(hex::encode(device.signing_key()), d.signing_key);
        assert_eq!(b64u(&device.encryption_key()), d.encryption_key_b64u);
        assert_eq!(b64u(&device.signing_key()), d.signing_key_b64u);
        assert_eq!(hex::encode(device.fingerprint()), d.fingerprint);
        assert_eq!(short_code(&device.fingerprint()), d.short_code);
    }
}

#[test]
fn revocations_match_the_vectors() {
    let v = vectors();
    let signer = DeviceKey::from_secret_bytes(&array(&v.signer_secret));
    assert!(!v.revocations.is_empty());
    for r in v.revocations {
        let message = revocation_message(&r.device_id).expect("message");
        assert_eq!(message, r.message);
        assert_eq!(hex::encode(signer.sign(&message)), r.signature, "{message}");
        assert!(verify(&signer.signing_key(), &message, &bytes(&r.signature)));
    }
}

#[test]
fn a_device_id_that_breaks_the_signed_text_is_refused() {
    for bad in ["", "dev:1", "dev 1", "dév", &"d".repeat(129)] {
        assert_eq!(revocation_message(bad), Err(E2eError::Field), "{bad:?}");
    }
}

#[test]
fn a_signature_verifies_only_for_its_key_and_message() {
    let device = DeviceKey::generate();
    let message = revocation_message(DEVICE).expect("message");
    let signature = device.sign(&message);
    assert!(verify(&device.signing_key(), &message, &signature));
    assert!(!verify(&DeviceKey::generate().signing_key(), &message, &signature));
    assert!(!verify(
        &device.signing_key(),
        "nexus-device-revoke:v1:dev_2",
        &signature
    ));
    assert!(!verify(&device.signing_key(), &message, &flipped(&signature, 3)));
    assert!(!verify(&device.signing_key(), &message, &signature[..63]));
}

#[test]
fn a_short_code_is_sixteen_base32_characters_of_ten_bytes() {
    let mut print = [0u8; KEY_LEN];
    assert_eq!(short_code(&print), "AAAAAAAAAAAAAAAA");
    print[..10].fill(0xff);
    assert_eq!(short_code(&print), "7777777777777777");
    print[10..].fill(0x55);
    assert_eq!(short_code(&print), "7777777777777777", "only the first 10 bytes count");
    // RFC 4648 §10: "fooba" is MZXW6YTB.
    print[..10].copy_from_slice(b"foobafooba");
    assert_eq!(short_code(&print), "MZXW6YTBMZXW6YTB");
    assert_ne!(
        fingerprint(&[1; KEY_LEN], None),
        fingerprint(&[1; KEY_LEN], Some(&[0; KEY_LEN])),
        "an empty field is not a zero key"
    );
}
