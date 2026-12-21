//! The update file's minisign signature, in the updater's format (`<file>.sig`): the base64 of a minisign signature
//! file. Its trusted comment carries `version:<x.y.z>` (`--app-version`), so a manifest cannot pair a new version
//! number with an older file. The cache and Nexus GPUI check downloads here.
//!
//! The key is a list: the base64 of one or more minisign key files, separated by whitespace. A release build lists the
//! active key, then the next key, whose secret half stays offline. A rotation signs with the next key, so builds that
//! trust it update without a gap.
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use semver::Version;

use crate::Failure;

/// Whether `bytes` are the file one of `pubkey`'s owners signed for `version`, downloaded from `url`. `pubkey` lists
/// the base64 of one or more minisign key files; `signature` is the base64 of a minisign signature file. The trusted
/// comment's `file:` must name the last part of `url`'s path, so a file signed for the same version under another name
/// (another platform's package, or the thin one) does not pass as this one.
pub fn verify(bytes: &[u8], signature: &str, pubkey: &str, version: &str, url: &str) -> Result<(), Failure> {
    let keys = keys(pubkey)
        .ok_or_else(|| Failure::new("missing_key", "This build's update verification key is invalid.", false))?;
    let signature = decode(signature)
        .and_then(|signature| Signature::decode(&signature).ok())
        .ok_or_else(failed)?;
    if !keys.iter().any(|key| key.verify(bytes, &signature, true).is_ok()) {
        return Err(failed());
    }
    // The global signature authenticates the trusted comment. Read it only after verification.
    let comment = signature.trusted_comment();
    version_matches(comment, version).ok_or_else(failed)?;
    let file = file_of(url).ok_or_else(failed)?;
    file_matches(comment, file).then_some(()).ok_or_else(failed)
}

/// The file name a download URL ends with: the last part of its path, without a query or fragment.
fn file_of(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next()?;
    path.rsplit('/').next().filter(|name| !name.is_empty())
}

/// Whether a verified trusted comment names `file` in its `file:` field.
fn file_matches(trusted_comment: &str, file: &str) -> bool {
    trusted_comment
        .split('\t')
        .any(|field| field.strip_prefix("file:") == Some(file))
}

/// Whether `signature` (a `.sig` in the updater's format) signs `bytes` with one of `pubkey`'s keys, and its trusted
/// comment names this `version` and this `file`. The file's name keeps another file signed for the same version from
/// passing as it. The Nexus host (nexus-remote's install.rs) is checked this way.
pub fn verify_signed_file(pubkey: &str, signature: &str, version: &str, file: &str, bytes: &[u8]) -> bool {
    let (Some(keys), Some(signature)) = (
        keys(pubkey),
        decode(signature).and_then(|signature| Signature::decode(&signature).ok()),
    ) else {
        return false;
    };
    if !keys.iter().any(|key| key.verify(bytes, &signature, true).is_ok()) {
        return false;
    }
    // The global signature authenticates the trusted comment. Read it only after verification.
    let comment = signature.trusted_comment();
    version_matches(comment, version).is_some() && file_matches(comment, file)
}

/// The keys `pubkey` lists, one per line or separated by spaces (as `updater-keys.txt` lists them), or None when it
/// lists none or any of them is invalid: a build with a broken key must say so, not quietly trust fewer keys.
fn keys(pubkey: &str) -> Option<Vec<PublicKey>> {
    let keys = pubkey
        .split_whitespace()
        .map(|key| decode(key).and_then(|key| PublicKey::decode(&key).ok()))
        .collect::<Option<Vec<_>>>()?;
    (!keys.is_empty()).then_some(keys)
}

fn decode(value: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(value.trim()).ok()?).ok()
}

/// The failure for an update that does not verify.
fn failed() -> Failure {
    Failure::new(
        "verification_failed",
        "The update could not be verified. Nothing was installed. Contact support or check again later.",
        false,
    )
}

pub(crate) fn version_matches(trusted_comment: &str, announced: &str) -> Option<()> {
    let signed = trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))?;
    let signed = Version::parse(signed.trim_start_matches('v')).ok()?;
    let expected = Version::parse(announced).ok()?;
    (signed == expected).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BYTES: &[u8] = include_bytes!("../fixtures/update.txt");
    const KEY: &str = include_str!("../fixtures/test.pub");
    const SIGNATURE: &str = include_str!("../fixtures/update.txt.sig");
    /// A second disposable key, as a release's next key. Its secret half was not kept.
    const NEXT: &str = include_str!("../fixtures/next.pub");
    const NEXT_SIGNATURE: &str = include_str!("../fixtures/update.txt.next.sig");

    /// Where the fixture's file is served: its signature names `update.txt`.
    const URL: &str = "https://downloads.example.test/desktop/1.0.0/update.txt";

    #[test]
    fn accepts_only_the_signed_bytes_and_version() {
        assert_eq!(verify(BYTES, SIGNATURE, KEY, "1.0.0", URL), Ok(()));
        let tampered = verify(b"tampered update", SIGNATURE, KEY, "1.0.0", URL).expect_err("tampered");
        assert_eq!(tampered.code, "verification_failed");
        let relabeled = verify(BYTES, SIGNATURE, KEY, "2.0.0", URL).expect_err("relabeled");
        assert_eq!(relabeled.code, "verification_failed");
        assert_eq!(
            verify(BYTES, "not base64", KEY, "1.0.0", URL)
                .expect_err("garbage")
                .code,
            "verification_failed"
        );
        assert_eq!(
            verify(BYTES, SIGNATURE, "", "1.0.0", URL).expect_err("no key").code,
            "missing_key"
        );
    }

    /// A file signed for this version under another name does not pass as the file the feed points to.
    #[test]
    fn accepts_only_the_file_name_the_signature_names() {
        for url in [
            "https://downloads.example.test/desktop/1.0.0/update.txt?x=1",
            "https://downloads.example.test/update.txt#top",
        ] {
            assert_eq!(verify(BYTES, SIGNATURE, KEY, "1.0.0", url), Ok(()), "{url}");
        }
        for url in [
            "https://downloads.example.test/desktop/1.0.0/nexus-desktop-1.0.0-windows-x86_64.zip",
            "https://downloads.example.test/desktop/1.0.0/update.txt/",
            "https://downloads.example.test/desktop/1.0.0/thin-update.txt",
            "",
        ] {
            let other = verify(BYTES, SIGNATURE, KEY, "1.0.0", url).expect_err("another file");
            assert_eq!(other.code, "verification_failed", "{url}");
        }
    }

    #[test]
    fn a_signed_file_must_match_its_key_version_and_name() {
        let check = |key, signature, version, file, bytes| verify_signed_file(key, signature, version, file, bytes);
        assert!(check(KEY, SIGNATURE, "1.0.0", "update.txt", BYTES));
        assert!(!check(KEY, SIGNATURE, "1.0.1", "update.txt", BYTES));
        assert!(!check(KEY, SIGNATURE, "1.0.0", "another.txt", BYTES));
        assert!(!check(KEY, SIGNATURE, "1.0.0", "update.txt", b"tampered"));
        assert!(!check(KEY, "", "1.0.0", "update.txt", BYTES));
        assert!(!check("", SIGNATURE, "1.0.0", "update.txt", BYTES));
    }

    #[test]
    fn either_listed_key_verifies() {
        let both = format!("{KEY} {NEXT}");
        let next_first = format!("{NEXT}\n{KEY}");
        for keys in [both.as_str(), next_first.as_str()] {
            assert_eq!(verify(BYTES, SIGNATURE, keys, "1.0.0", URL), Ok(()));
            assert_eq!(verify(BYTES, NEXT_SIGNATURE, keys, "1.0.0", URL), Ok(()));
            assert!(verify_signed_file(keys, NEXT_SIGNATURE, "1.0.0", "update.txt", BYTES));
            let tampered = verify(b"tampered", NEXT_SIGNATURE, keys, "1.0.0", URL).expect_err("tampered");
            assert_eq!(tampered.code, "verification_failed");
        }
        // A key that is not listed is not trusted.
        let unlisted = verify(BYTES, NEXT_SIGNATURE, KEY, "1.0.0", URL).expect_err("unlisted");
        assert_eq!(unlisted.code, "verification_failed");
        assert!(!verify_signed_file(KEY, NEXT_SIGNATURE, "1.0.0", "update.txt", BYTES));
    }

    #[test]
    fn one_invalid_key_disables_the_list() {
        let broken = format!("{KEY} not-a-key");
        assert_eq!(
            verify(BYTES, SIGNATURE, &broken, "1.0.0", URL)
                .expect_err("broken")
                .code,
            "missing_key"
        );
        assert_eq!(
            verify(BYTES, SIGNATURE, " \n ", "1.0.0", URL).expect_err("blank").code,
            "missing_key"
        );
        assert!(!verify_signed_file(&broken, SIGNATURE, "1.0.0", "update.txt", BYTES));
    }
}
