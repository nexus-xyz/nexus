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
            sealed: SealedFile { file, seal },
            old,
        };
        vault.clear_moved()?;
        Ok(vault)
    }

    /// Moves every entry of the old store into the file, and deletes again what moved before and is back.
    pub(crate) fn clear_moved(&self) -> Result<(), String> {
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
    fn a_file_that_does_not_open_stops_the_engine_and_moves_nothing() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Before::default();
        old.put("a", "value");
        std::fs::write(dir.path().join(FILE), "damaged").expect("write");
        assert!(open(dir.path(), &old, Mirror).is_err());
        assert_eq!(old.has(), ["a"]);
        assert_eq!(std::fs::read(dir.path().join(FILE)).expect("read"), b"damaged");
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
