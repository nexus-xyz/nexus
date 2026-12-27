//! Windows, with the agent sandbox on: what a local engine that an app other than Nexus for desktop starts saves for the
//! person, such as the values of the MCP servers and the provider keys. The engine keeps them in a sealed file of its
//! own, in the folder of its settings, which the sandbox closes.
//!
//! - **What the engine saved in Credential Manager before moves in** when the engine starts.
//! - **It leaves the old store last**, once the file reads back with it.
//! - **An entry moves once.** Windows can put a deleted entry back (`crate::os_entries`). The file remembers what moved,
//!   so an old value that is back is deleted again, at the engine's next start and before an agent starts in the
//!   sandbox. A value that did not move before was saved since, and it is the newest.
//! - **A failure is an error.** The engine never goes on with the old store.
//! - **A file that does not open stops no engine.** Every read and change is an error then, until the person starts a new
//!   file ([`EngineVault::start_fresh`]).

use std::path::PathBuf;

use crate::sealed_vault::{Old, Seal, SealedFile};

/// The store that the engine used before, with its entries under the engine's name only.
pub trait OldStore: Old {
    fn accounts(&self) -> Result<Vec<String>, String>;
}

/// The file's name, beside the settings.
pub const FILE: &str = "vault.bin";

/// The name that the engine was started with (`NEXUS_DESKTOP_KEYCHAIN_SERVICE`). The entries of Nexus for desktop are
/// not the engine's to move.
pub fn own_name(named: Option<&str>) -> Result<String, String> {
    use crate::secrets::keychain_services;
    let theirs = [false, true].map(|mac| keychain_services(None, mac).0);
    match named.filter(|name| !name.is_empty()) {
        Some(name) if !theirs.iter().any(|their| their.eq_ignore_ascii_case(name)) => Ok(name.to_string()),
        _ => Err(
            "The saved values of Nexus for desktop are under this engine's name, so it cannot move them. \
             Start it with a name of its own in NEXUS_DESKTOP_KEYCHAIN_SERVICE."
                .into(),
        ),
    }
}

pub struct EngineVault {
    sealed: SealedFile,
    old: Box<dyn OldStore>,
}

impl std::fmt::Debug for EngineVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineVault")
            .field("file", &self.sealed.file)
            .finish_non_exhaustive()
    }
}

impl EngineVault {
    /// Opens the file and moves the old entries in. Close its folder to agents first.
    pub fn open(file: PathBuf, seal: Box<dyn Seal>, old: Box<dyn OldStore>) -> Result<Self, String> {
        let vault = Self {
            sealed: SealedFile::new(file, seal),
            old,
        };
        match vault.clear_moved() {
            Err(error) if !vault.is_broken() => Err(error),
            _ => Ok(vault),
        }
    }

    /// Whether the file is there and does not open: it is damaged, or Windows lost the key to it.
    pub fn is_broken(&self) -> bool {
        self.sealed.is_broken()
    }

    /// Sets a file that never opens again aside, and starts one with what the old store has. An `Err` says for the person
    /// why not.
    pub fn start_fresh(&self) -> Result<(), String> {
        self.sealed.start_fresh()?;
        self.clear_moved()
    }

    /// Moves every entry of the old store into the file, and deletes again what moved before and is back. A file that
    /// does not open takes nothing, so it is an `Err` while the old store has an entry.
    pub(crate) fn clear_moved(&self) -> Result<(), String> {
        if self.is_broken() {
            return match self.old.accounts()?.is_empty() {
                true => Ok(()),
                false => Err(crate::secrets::BROKEN.into()),
            };
        }
        let map = self.sealed.read()?;
        let mut accounts = self.old.accounts()?;
        accounts.extend(SealedFile::open_accounts(&map));
        accounts
            .iter()
            .try_for_each(|account| self.sealed.move_in(&map, account, &*self.old))
    }

    pub fn try_get(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.sealed.read()?.remove(account))
    }

    pub fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        if let Err(error) = self.sealed.change(account, Some(secret), &*self.old)? {
            eprintln!("nexus-host: the old entry was not removed: {error}");
        }
        Ok(())
    }

    /// Deletes the entry in the file, and in the old store when it is back there.
    pub fn delete(&self, account: &str) -> Result<(), String> {
        self.sealed.change(account, None, &*self.old)?
    }
}

/// The entries of Credential Manager under `name`.
#[cfg(windows)]
pub struct CredentialManager {
    pub name: String,
}

#[cfg(windows)]
impl OldStore for CredentialManager {
    fn accounts(&self) -> Result<Vec<String>, String> {
        let fail = |error: keyring::Error| format!("Credential Manager did not list the saved values: {error}");
        if let Err(error) = keyring::Entry::store_status() {
            return Err(format!("Credential Manager did not open: {error}"));
        }
        // `keyring` names an entry `<account>.<name>`.
        let ending = format!(".{}", self.name);
        let mut accounts = Vec::new();
        for entry in keyring_core::Entry::search(&Default::default()).map_err(fail)? {
            let Some((service, user)) = entry.get_specifiers() else {
                continue;
            };
            // The name and the account can have dots, so only the whole target and the saved account tell them apart.
            let target = format!("{user}.{service}");
            let Some(account) = target.strip_suffix(&ending) else {
                continue;
            };
            match entry.get_attributes() {
                Ok(saved) if saved.get("username").is_some_and(|user| user == account) => {
                    accounts.push(account.to_string());
                }
                Ok(_) | Err(keyring::Error::NoEntry) => {}
                Err(error) => return Err(fail(error)),
            }
        }
        Ok(accounts)
    }
}

#[cfg(windows)]
impl Old for CredentialManager {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        use crate::own_keychain::Store as _;
        crate::own_keychain::OsStore
            .read(&self.name, account)
            .map_err(|error| format!("Credential Manager did not answer: {error}"))
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        use crate::own_keychain::Store as _;
        crate::own_keychain::OsStore
            .delete(&self.name, account)
            .map_err(|error| format!("Credential Manager did not delete a saved value: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::sealed_vault::tests::Mirror;

    #[derive(Clone, Default)]
    struct Before(Arc<Mutex<BTreeMap<String, String>>>);

    impl Before {
        fn put(&self, account: &str, secret: &str) {
            self.0.lock().expect("lock").insert(account.into(), secret.into());
        }

        fn has(&self) -> Vec<String> {
            self.0.lock().expect("lock").keys().cloned().collect()
        }
    }

    impl OldStore for Before {
        fn accounts(&self) -> Result<Vec<String>, String> {
            Ok(self.has())
        }
    }

    impl Old for Before {
        fn read(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().expect("lock").get(account).cloned())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.0.lock().expect("lock").remove(account);
            Ok(())
        }
    }

    fn open(dir: &Path, old: &Before, seal: impl Seal + 'static) -> Result<EngineVault, String> {
        EngineVault::open(dir.join(FILE), Box::new(seal), Box::new(old.clone()))
    }

    #[test]
    fn every_old_entry_moves_and_a_change_is_saved() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        old.put("mcp-servers", "values");
        old.put("provider-key", "first");
        let vault = open(dir.path(), &old, Mirror).expect("open");
        assert!(old.has().is_empty(), "the old store has nothing left: {:?}", old.has());
        let bytes = std::fs::read(dir.path().join(FILE)).expect("the file");
        assert!(!String::from_utf8_lossy(&bytes).contains("first"), "sealed");
        assert_eq!(vault.try_get("provider-key"), Ok(Some("first".into())));
        vault.set("provider-key", "second").expect("save");
        vault.delete("mcp-servers").expect("delete");
        let again = open(dir.path(), &old, Mirror).expect("open again");
        assert_eq!(again.try_get("provider-key"), Ok(Some("second".into())));
        assert_eq!(again.try_get("mcp-servers"), Ok(None));
    }

    #[test]
    fn an_old_entry_that_is_back_never_takes_the_place_of_a_newer_value() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        old.put("provider-key", "first");
        let vault = open(dir.path(), &old, Mirror).expect("open");
        vault.set("provider-key", "second").expect("save");
        old.put("provider-key", "first");
        let vault = open(dir.path(), &old, Mirror).expect("open again");
        assert_eq!(vault.try_get("provider-key"), Ok(Some("second".into())));
        assert!(old.has().is_empty());

        vault.delete("provider-key").expect("delete");
        old.put("provider-key", "first");
        let vault = open(dir.path(), &old, Mirror).expect("open again");
        assert_eq!(vault.try_get("provider-key"), Ok(None), "it stays deleted");
        assert!(old.has().is_empty());

        // A value that did not move before was saved since.
        for newer in ["third", "fourth"] {
            old.put("provider-key", newer);
            let vault = open(dir.path(), &old, Mirror).expect("open again");
            assert_eq!(vault.try_get("provider-key"), Ok(Some(newer.into())));
            assert!(old.has().is_empty());
        }
    }

    #[test]
    fn an_old_entry_that_is_back_goes_while_the_engine_runs() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        old.put("a", "first");
        old.put("b", "first");
        let vault = open(dir.path(), &old, Mirror).expect("open");
        old.put("a", "first");
        vault.clear_moved().expect("clear");
        assert!(old.has().is_empty());
        old.put("b", "first");
        vault.delete("b").expect("delete");
        assert!(old.has().is_empty());
        assert_eq!(vault.try_get("a"), Ok(Some("first".into())));
        assert_eq!(vault.try_get("b"), Ok(None));
    }

    #[test]
    fn an_entry_stays_in_the_old_store_until_the_file_reads_back() {
        /// Writes a file that opens as an empty map.
        struct Forgets;
        impl Seal for Forgets {
            fn seal(&self, _: &[u8]) -> Result<Vec<u8>, String> {
                Ok(b"{}".to_vec())
            }
            fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
                Ok(sealed.to_vec())
            }
        }
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        old.put("a", "value");
        assert!(open(dir.path(), &old, Forgets).is_err());
        assert_eq!(old.has(), ["a"]);
    }

    #[test]
    fn with_a_file_that_does_not_open_the_engine_starts_and_saves_nothing() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        std::fs::write(dir.path().join(FILE), "damaged").expect("write");
        let vault = open(dir.path(), &old, Mirror).expect("the engine starts");
        assert!(vault.is_broken());
        assert_eq!(
            vault.clear_moved(),
            Ok(()),
            "the old store is empty, so an agent can start"
        );
        old.put("a", "value");
        assert!(vault.clear_moved().is_err(), "no agent starts beside a value");
        assert!(vault.try_get("a").is_err());
        assert!(vault.set("a", "new").is_err() && vault.delete("a").is_err());
        assert_eq!(old.has(), ["a"]);
        assert!(
            open(dir.path(), &old, Mirror).is_ok(),
            "nor does an entry stop the engine"
        );
        assert_eq!(std::fs::read(dir.path().join(FILE)).expect("read"), b"damaged");
    }

    #[test]
    fn a_new_file_has_what_the_old_store_has() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        std::fs::write(dir.path().join(FILE), "damaged").expect("write");
        old.put("a", "value");
        let vault = open(dir.path(), &old, Mirror).expect("open");
        vault.start_fresh().expect("start fresh");
        assert!(!vault.is_broken() && old.has().is_empty());
        assert_eq!(vault.try_get("a"), Ok(Some("value".into())));
        vault.set("b", "new").expect("save");
        vault.start_fresh().expect("a second call changes nothing");
        assert_eq!(vault.try_get("b"), Ok(Some("new".into())));
        assert_eq!(std::fs::read_dir(dir.path()).expect("the folder").count(), 2);
    }

    #[test]
    fn a_file_that_does_not_read_still_stops_the_engine() {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::create_dir(dir.path().join(FILE)).expect("a folder in its place");
        assert!(open(dir.path(), &Before::default(), Mirror).is_err());
    }

    #[test]
    fn the_name_of_nexus_for_desktop_is_refused() {
        for named in [
            None,
            Some(""),
            Some("xyz.nexus.desktop"),
            Some("XYZ.Nexus.Desktop"),
            Some("xyz.nexus.desktop-gpui"),
        ] {
            assert!(own_name(named).is_err(), "{named:?}");
        }
        assert_eq!(own_name(Some("test.app.engine")), Ok("test.app.engine".into()));
    }
}
