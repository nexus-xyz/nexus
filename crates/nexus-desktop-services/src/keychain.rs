//! The app's keychain: one per process, and every secret read and write goes through it. Each item is read
//! at most once per launch and held (`nexus_desktop_core::own_keychain`), so a caller never goes to the OS store on its
//! own.
//!
//! - **macOS:** items live under this app's own service, [`OWN_SERVICE`], which macOS lets it read without asking. An
//!   item the Nexus app saved (`xyz.nexus.desktop`) is read once and copied there. It shows a dialog only
//!   when the old item does not trust this app yet. The old item stays in place. `keychain-moves-<service>.json` in
//!   this build's data folder records which ones were tried.
//! - **Linux:** the owner-only file `vault.json` (`Vault::native`), which never asks for anything. With
//!   `NEXUS_DESKTOP_LINUX_KEYRING` on, the Secret Service, moving each entry there from the file (`secrets::Keyring`).
//! - **Windows:** no per-app rule, so the Nexus app's items are read in place, as before, and held. With
//!   `NEXUS_DESKTOP_AGENT_SANDBOX` on, they move to a sealed file in a folder closed to agents
//!   (`nexus_desktop_core::sealed_vault`), and stay there when it is off again.
//! - `NEXUS_DESKTOP_KEYCHAIN_SERVICE` names the old service instead (development, and the manual test with
//!   throwaway items). On macOS the own service is then that name with `-gpui` added.
//!   `NEXUS_DESKTOP_KEYCHAIN=memory`, `npm run measure` and tests keep secrets in memory only. `=file` and `=os`
//!   choose the store as `Vault::native` does; the OS store is always read through the own keychain.

use std::sync::{Arc, OnceLock};

use nexus_desktop_core::own_keychain::{OsStore, OwnKeychain, Unread};
use nexus_desktop_core::secrets::{Vault, keychain_services as services};

/// This app's own keychain service on macOS: its bundle id.
pub const OWN_SERVICE: &str = "xyz.nexus.desktop-gpui";

static VAULT: OnceLock<Vault> = OnceLock::new();

/// Where every secret is kept, for every caller.
pub fn vault() -> Vault {
    VAULT.get_or_init(open).clone()
}

/// For the background service, before its first read: this process never shows the Linux keyring's unlock dialog, which
/// nobody may be there to answer, and leaves the saved entries where they are.
pub fn never_ask() {
    VAULT.get_or_init(|| open().unasked());
}

fn open() -> Vault {
    if cfg!(any(test, feature = "test-support")) || crate::measure::on() {
        return Vault::Memory(Default::default());
    }
    // `Vault::native` picks the store: the file on Linux, memory when asked. Only the OS store goes on from here.
    match Vault::native() {
        Vault::Os => {}
        other => return other,
    }
    let named = crate::config::keychain_service();
    let (service, old) = services(named.as_deref(), cfg!(target_os = "macos"));
    // One record per old service, so a test with throwaway items never marks the real ones as tried.
    let record = old
        .as_ref()
        .and_then(|old| Some(crate::paths::own_data_dir()?.join(format!("keychain-moves-{old}.json"))));
    let own = Vault::Own(Arc::new(OwnKeychain::new(
        Box::new(OsStore),
        &service,
        old.as_deref(),
        record,
    )));
    sealed(own)
}

/// Windows: with the agent sandbox on, the secrets move from Credential Manager to a sealed file in a folder closed to
/// agents (`nexus_desktop_core::sealed_vault`). From then on the file is the store, with the sandbox off too, so a
/// sign-in and a sign-out count in both. Elsewhere, `own`.
fn sealed(own: Vault) -> Vault {
    #[cfg(windows)]
    if let Some(dir) = crate::agent_sandbox::sealed_dir() {
        let sandbox = nexus_desktop_core::agent_sandbox::enabled();
        return sealed_in(&dir, sandbox, Box::new(nexus_desktop_core::sealed_vault::Dpapi), own);
    }
    own
}

#[cfg(any(test, windows))]
fn sealed_in(
    dir: &std::path::Path,
    sandbox: bool,
    seal: Box<dyn nexus_desktop_core::sealed_vault::Seal>,
    own: Vault,
) -> Vault {
    let file = dir.join("vault.bin");
    let there = nexus_desktop_core::sealed_vault::in_use(&file);
    if !sandbox && !there {
        return own;
    }
    if sandbox {
        if let Err(error) = nexus_client::config::create_private_dir(dir) {
            log::warn!("keychain: the sealed vault's folder could not be made: {error}");
            if !there {
                return own;
            }
        }
        #[cfg(windows)]
        if let Err(error) = nexus_host::agent_sandbox::close_folders(&nexus_desktop_core::agent_sandbox::Plan {
            closed: vec![dir.to_path_buf()],
            ..Default::default()
        }) {
            log::warn!("keychain: {error}");
        }
    }
    let sealed = Vault::Sealed(Arc::new(nexus_desktop_core::sealed_vault::SealedVault::new(
        file, seal, own,
    )));
    if sandbox {
        nexus_host::agent_sandbox::clear_before_agents(sealed.clone());
    }
    sealed
}

/// The plain sentence for a sealed file that does not open now, and may later. Until it does, nothing is saved.
const SEALED_SENTENCE: &str = "Nexus could not open its file of saved sign-ins, so it cannot save a new one. \
                               You can sign in now, but Nexus will ask again at the next start.";

/// The plain sentence for a sealed file that never opens again: the next sign-in starts a new one ([`save_new_sign_in`]).
const LOST_SENTENCE: &str = "Nexus could not open your saved sign-in on this computer. Sign in again to continue.";
/// The same for a person whose MCP servers have saved keys, which were in the file too.
const LOST_WITH_KEYS_SENTENCE: &str = "Nexus could not open the saved sign-in and MCP server keys on this computer. \
                                       Sign in again, then enter the keys again in Settings.";

fn sealed_sentence(sealed: &nexus_desktop_core::sealed_vault::SealedVault) -> &'static str {
    let has_keys = || {
        let settings = crate::desktop_settings::load();
        settings
            .mcp_servers
            .iter()
            .any(nexus_desktop_core::mcp_list::shows_saved_fields)
    };
    match sealed.is_lost() {
        false => SEALED_SENTENCE,
        true if has_keys() => LOST_WITH_KEYS_SENTENCE,
        true => LOST_SENTENCE,
    }
}

/// The plain sentence for a sign-in that could not be read.
fn sign_in_sentence(unread: &Unread) -> Option<String> {
    let sentence = match unread {
        Unread::NoKeychain => return None,
        Unread::Denied => {
            "The keychain did not let Nexus use the sign-in from the old Nexus app. \
                           Nexus will not ask for it again. Sign in to continue."
        }
        Unread::Failed(_) => "Nexus could not read your saved sign-in from the keychain. Sign in to continue.",
    };
    Some(sentence.into())
}

/// The plain sentence for a device key that could not be read.
fn device_key_sentence(unread: &Unread) -> String {
    match unread {
        Unread::NoKeychain => "Nexus could not find the system keychain for this computer's device key.".into(),
        Unread::Denied => "The keychain did not let Nexus read this computer's device key from the old Nexus app. \
                           Nexus made no new key, so your paired devices still match. \
                           Choose Try again to be asked once more."
            .into(),
        Unread::Failed(error) => format!("The keychain did not give this computer's device key: {error}"),
    }
}

/// `gateway`'s saved sign-in. An `Err` is the sentence that says why there is none.
pub fn token(gateway: &str) -> Result<Option<String>, String> {
    token_in(vault(), gateway)
}

fn token_in(vault: Vault, gateway: &str) -> Result<Option<String>, String> {
    match vault {
        Vault::Own(own) => match own.read(gateway) {
            Ok(secret) => Ok(secret),
            Err(unread) => sign_in_sentence(&unread).map_or(Ok(None), Err),
        },
        Vault::Sealed(sealed) if !sealed.opens() => Err(sealed_sentence(&sealed).into()),
        other => Ok(other.get(gateway)),
    }
}

/// Whether `gateway` has a sign-in this app already holds, without ever showing a dialog: Settings › Gateways lists
/// every known Gateway, and must not ask once per Gateway for the Nexus app's items.
pub fn has_sign_in(gateway: &str) -> bool {
    match vault() {
        Vault::Own(own) => own.peek(gateway).is_some(),
        other => other.get(gateway).is_some(),
    }
}

/// Why the saved sign-in for `gateway` could not be read at launch, for the sign-in screen. Reads only the held answer or
/// the sealed file, so the UI thread never waits on the keychain.
pub fn sign_in_notice(gateway: &str) -> Option<String> {
    sign_in_notice_in(vault(), gateway)
}

fn sign_in_notice_in(vault: Vault, gateway: &str) -> Option<String> {
    match vault {
        Vault::Own(own) => own.held(gateway)?.err().and_then(|unread| sign_in_sentence(&unread)),
        Vault::Sealed(sealed) => (!sealed.opens()).then(|| sealed_sentence(&sealed).into()),
        _ => None,
    }
}

/// Keep `token` as `gateway`'s sign-in. A failure is logged: the window stays signed in, the next start does not.
pub fn save_token(gateway: &str, token: &str) {
    save_token_in(vault(), gateway, token);
}

/// [`save_token`] after the person signed in, in the browser or with a key: a sealed file that never opens again makes
/// place for a new one first. A switch of organization is no sign-in, and never does that.
pub fn save_new_sign_in(gateway: &str, token: &str) {
    save_new_sign_in_in(vault(), gateway, token);
}

fn save_new_sign_in_in(vault: Vault, gateway: &str, token: &str) {
    if vault.is_broken()
        && let Err(error) = vault.start_fresh()
    {
        eprintln!("nexus-desktop-gpui: keychain: {error}");
    }
    save_token_in(vault, gateway, token);
}

fn save_token_in(vault: Vault, gateway: &str, token: &str) {
    if let Err(error) = vault.set(gateway, token) {
        eprintln!(
            "nexus-desktop-gpui: keychain: the sign-in was not saved, so the next start asks to sign in: {error}"
        );
    }
}

/// Remove `gateway`'s sign-in. A failure is logged.
pub fn forget_token(gateway: &str) {
    if let Err(error) = vault().delete(gateway) {
        eprintln!("nexus-desktop-gpui: keychain: the sign-in was not removed: {error}");
    }
}

/// This computer's device key for `gateway`, as stored text, or None when there is none yet. An `Err` is never "none":
/// a new key would orphan the device the person paired.
pub fn device_key(gateway: &str) -> Result<Option<String>, String> {
    let account = nexus_desktop_core::device_key::account(gateway);
    match vault() {
        Vault::Own(own) => own.read(&account).map_err(|unread| device_key_sentence(&unread)),
        other => other.try_get(&account),
    }
}

/// The person chose Try again: a device key the keychain refused is asked for once more.
pub fn retry_device_key(gateway: &str) {
    if let Vault::Own(own) = vault() {
        own.retry(&nexus_desktop_core::device_key::account(gateway));
    }
}

pub fn save_device_key(gateway: &str, text: &str) -> Result<(), String> {
    vault().set(&nexus_desktop_core::device_key::account(gateway), text)
}

pub fn forget_device_key(gateway: &str) -> Result<(), String> {
    vault().delete(&nexus_desktop_core::device_key::account(gateway))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_never_touch_the_persons_keychain() {
        assert!(matches!(vault(), Vault::Memory(_)));
    }

    #[test]
    fn macos_copies_from_the_old_service_and_the_others_read_it_in_place() {
        assert_eq!(
            services(None, true),
            (OWN_SERVICE.to_string(), Some("xyz.nexus.desktop".to_string()))
        );
        assert_eq!(
            services(Some("xyz.nexus.desktop.test"), true),
            (
                "xyz.nexus.desktop.test-gpui".to_string(),
                Some("xyz.nexus.desktop.test".to_string())
            )
        );
        assert_eq!(services(None, false), ("xyz.nexus.desktop".to_string(), None));
        assert_eq!(services(Some(""), false), ("xyz.nexus.desktop".to_string(), None));
        assert_eq!(services(Some("dev"), false), ("dev".to_string(), None));
    }

    #[test]
    fn a_missing_keychain_is_silent_at_sign_in() {
        assert_eq!(sign_in_sentence(&Unread::NoKeychain), None);
        assert!(sign_in_sentence(&Unread::Failed("locked".into())).is_some());
        assert!(device_key_sentence(&Unread::NoKeychain).contains("device key"));
    }

    /// Bytes that do not open when they are damaged.
    struct Backwards;

    impl nexus_desktop_core::sealed_vault::Seal for Backwards {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.iter().rev().copied().collect())
        }

        fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
            self.seal(sealed)
        }
    }

    /// One computer: Credential Manager and the folder of the sealed file.
    struct Computer {
        dir: tempfile::TempDir,
        old: Vault,
    }

    impl Computer {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().expect("folder"),
                old: Vault::Memory(Default::default()),
            }
        }

        /// The store of a start with the sandbox on or off.
        fn start(&self, sandbox: bool) -> Vault {
            sealed_in(self.dir.path(), sandbox, Box::new(Backwards), self.old.clone())
        }
    }

    #[test]
    fn a_sign_in_and_a_sign_out_count_with_the_sandbox_on_and_off() {
        for (before, after) in [(true, false), (false, true)] {
            let computer = Computer::new();
            // The sandbox was on once.
            save_token_in(computer.start(true), GATEWAY, "first");
            assert_eq!(token_in(computer.start(before), GATEWAY), Ok(Some("first".into())));
            // The same sign-in, so signing out ends this one on Gateway too.
            assert_eq!(token_in(computer.start(after), GATEWAY), Ok(Some("first".into())));

            computer.start(before).delete(GATEWAY).expect("sign out");
            assert_eq!(token_in(computer.start(after), GATEWAY), Ok(None));
            assert_eq!(token_in(computer.start(before), GATEWAY), Ok(None));

            save_token_in(computer.start(after), GATEWAY, "second");
            assert_eq!(token_in(computer.start(before), GATEWAY), Ok(Some("second".into())));
            assert_eq!(computer.old.get(GATEWAY), None);
        }
    }

    #[test]
    fn with_the_sandbox_never_on_nothing_moves() {
        let computer = Computer::new();
        save_token_in(computer.start(false), GATEWAY, "token");
        assert_eq!(computer.old.get(GATEWAY).as_deref(), Some("token"));
        assert!(!computer.dir.path().join("vault.bin").exists());
    }

    /// An earlier Desktop does not open the file with the sandbox off: it asks for a sign-in and saves it in Credential
    /// Manager.
    #[test]
    fn a_sign_in_of_an_earlier_desktop_is_the_newest() {
        let computer = Computer::new();
        save_token_in(computer.start(true), GATEWAY, "first");
        computer.old.set(GATEWAY, "second").expect("the earlier Desktop saves");
        assert_eq!(token_in(computer.start(false), GATEWAY), Ok(Some("second".into())));
        assert_eq!(token_in(computer.start(true), GATEWAY), Ok(Some("second".into())));
    }

    #[test]
    fn a_new_sign_in_starts_a_new_sealed_file_when_the_old_one_never_opens() {
        for sandbox in [false, true] {
            let computer = Computer::new();
            save_token_in(computer.start(true), GATEWAY, "first");
            let file = computer.dir.path().join("vault.bin");
            std::fs::write(&file, "damaged").expect("damage it");

            let vault = computer.start(sandbox);
            save_token_in(vault.clone(), GATEWAY, "another organization");
            assert_eq!(std::fs::read(&file).expect("the file"), b"damaged", "no sign-in");
            save_new_sign_in_in(vault.clone(), GATEWAY, "second");
            assert_eq!(sign_in_notice_in(vault, GATEWAY), None);
            assert_eq!(token_in(computer.start(sandbox), GATEWAY), Ok(Some("second".into())));
            assert_eq!(std::fs::read_dir(computer.dir.path()).expect("folder").count(), 2);

            // Without the new file, the one that was set aside still says that the sealed file is the store.
            std::fs::remove_file(&file).expect("remove");
            save_new_sign_in_in(computer.start(false), GATEWAY, "third");
            assert_eq!(computer.old.get(GATEWAY), None);
            assert!(file.exists());
        }
    }

    #[test]
    fn a_sign_in_never_sets_aside_a_sealed_file_that_opened_at_the_start() {
        let computer = Computer::new();
        let vault = computer.start(true);
        save_token_in(vault.clone(), GATEWAY, "first");
        let file = computer.dir.path().join("vault.bin");
        std::fs::write(&file, "damaged").expect("damage it");
        assert_eq!(
            sign_in_notice_in(vault.clone(), GATEWAY).as_deref(),
            Some(SEALED_SENTENCE)
        );
        save_new_sign_in_in(vault, GATEWAY, "second");
        assert_eq!(std::fs::read(&file).expect("the file"), b"damaged");
        assert_eq!(computer.old.get(GATEWAY), None);
    }

    #[test]
    fn a_sealed_file_that_does_not_open_is_said_and_nothing_goes_past_it() {
        for sandbox in [false, true] {
            let computer = Computer::new();
            save_token_in(computer.start(true), GATEWAY, "first");
            let file = computer.dir.path().join("vault.bin");
            let whole = std::fs::read(&file).expect("the file");
            std::fs::write(&file, "damaged").expect("damage it");
            computer.old.set("other", "value").expect("save");

            let vault = computer.start(sandbox);
            assert_eq!(token_in(vault.clone(), GATEWAY), Err(LOST_SENTENCE.into()));
            assert_eq!(
                sign_in_notice_in(vault.clone(), GATEWAY).as_deref(),
                Some(LOST_SENTENCE)
            );
            assert!(vault.set(GATEWAY, "new").is_err());
            assert!(vault.delete(GATEWAY).is_err());
            assert!(vault.try_get("other").is_err());
            assert_eq!(computer.old.get(GATEWAY), None, "nothing is saved in the old store");
            assert_eq!(computer.old.get("other").as_deref(), Some("value"), "nothing leaves it");
            assert_eq!(std::fs::read(&file).expect("the file"), b"damaged");

            std::fs::write(&file, whole).expect("it opens again");
            assert_eq!(token_in(computer.start(sandbox), GATEWAY), Ok(Some("first".into())));
        }
    }

    // A sign-in that is not saved, and one that cannot be read, on the store each system uses. The sign-in spec has no
    // rule for either (SI-dead-token covers a token Gateway refuses), so these pin today's behaviour: the next launch
    // asks to sign in again and says nothing about why.

    const GATEWAY: &str = "https://gateway.example.test";

    /// The OS store, empty, refusing every write: Credential Manager refuses a secret over 2,560 bytes, and a
    /// keychain or keyring the person left locked refuses one too. `locked` makes it a locked Secret Service, which
    /// refuses reads as well.
    struct Refusing {
        locked: bool,
    }

    impl nexus_desktop_core::own_keychain::Store for Refusing {
        fn read(&self, _: &str, _: &str) -> Result<Option<String>, keyring::Error> {
            match self.locked {
                true => Err(keyring::Error::NoStorageAccess("left locked".into())),
                false => Ok(None),
            }
        }

        fn write(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
            Err("the store refused the write".into())
        }

        fn write_kept(&self, _: &str, _: &str, _: &str) -> Result<(), keyring::Error> {
            Err(keyring::Error::NoStorageAccess("left locked".into()))
        }

        fn delete(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    /// macOS and Windows keep the sign-in in the OS store through the own keychain (`open`).
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn a_refused_save_leaves_the_next_launch_signed_out_with_no_reason() {
        let launch = || {
            let (service, old) = services(None, cfg!(target_os = "macos"));
            Vault::Own(Arc::new(OwnKeychain::new(
                Box::new(Refusing { locked: false }),
                &service,
                old.as_deref(),
                None,
            )))
        };
        // The window that signed in gets no answer: the failure goes to stderr only.
        save_token_in(launch(), GATEWAY, "token");
        let next = launch();
        assert_eq!(token_in(next.clone(), GATEWAY), Ok(None));
        assert_eq!(sign_in_notice_in(next, GATEWAY), None);
    }

    /// Linux with `NEXUS_DESKTOP_LINUX_KEYRING` on and the keyring left locked: the save fails, and the next launch's
    /// read fails too. `Vault::Keyring` says why ("The keyring stayed locked…"), but `token` drops that sentence.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_locked_keyring_drops_the_sign_in_and_its_reason() {
        let dir = tempfile::tempdir().expect("folder");
        let launch = || {
            Vault::Keyring(Arc::new(nexus_desktop_core::secrets::Keyring::new(
                Box::new(Refusing { locked: true }),
                "xyz.nexus.desktop",
                dir.path().join("vault.json"),
            )))
        };
        assert!(launch().set(GATEWAY, "token").is_err(), "the locked keyring refuses");
        save_token_in(launch(), GATEWAY, "token");
        let next = launch();
        let read = next.try_get(GATEWAY).expect_err("the locked keyring refuses the read");
        assert!(read.contains("locked"), "{read}");
        assert_eq!(token_in(next.clone(), GATEWAY), Ok(None));
        assert_eq!(sign_in_notice_in(next, GATEWAY), None);
    }

    /// Linux's default store, `vault.json`, unreadable (a hand edit, a disk that cut it short): it reads as never signed
    /// in, with no notice. Every save reads the file first, so each new sign-in fails to save too, and the file stays.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_unreadable_vault_reads_as_never_signed_in_and_refuses_every_save() {
        let dir = tempfile::tempdir().expect("folder");
        let file = dir.path().join("vault.json");
        std::fs::write(&file, "{\"https://gateway.example.test\": \"tok").expect("cut-short file");
        let vault = Vault::File(file.clone());
        assert!(vault.try_get(GATEWAY).is_err(), "the store knows it could not read");
        assert_eq!(token_in(vault.clone(), GATEWAY), Ok(None));
        assert_eq!(sign_in_notice_in(vault.clone(), GATEWAY), None);
        save_token_in(vault.clone(), GATEWAY, "new token");
        assert_eq!(token_in(vault, GATEWAY), Ok(None), "the next launch asks again");
        assert_eq!(
            std::fs::read_to_string(&file).expect("file"),
            "{\"https://gateway.example.test\": \"tok"
        );
    }

    #[test]
    fn the_sentences_say_what_happened_without_the_error_text() {
        let denied = sign_in_sentence(&Unread::Denied).expect("a denied prompt shows a notice");
        assert!(denied.contains("old Nexus app") && denied.contains("Sign in"));
        let device = device_key_sentence(&Unread::Denied);
        assert!(device.contains("Try again") && device.contains("no new key"));
    }
}
