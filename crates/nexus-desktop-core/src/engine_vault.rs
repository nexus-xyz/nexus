//! Windows, with the agent sandbox on: what a local engine that an app other than Nexus for desktop starts saves for the
//! person, such as the values of the MCP servers and the provider keys. The engine keeps them in a sealed file of its
//! own, in the folder of its settings, which the sandbox closes.
//!
//! - **What the engine saved in Credential Manager before moves in** when the engine starts.
//! - **It leaves the old store last**, once the file reads back with it.
//! - **A failure is an error.** The engine never goes on with the old store.

use std::path::PathBuf;

use crate::sealed_vault::{Seal, SealedFile};

/// The store that the engine used before, with its entries under the engine's name only.
pub trait OldStore: Send + Sync {
    fn accounts(&self) -> Result<Vec<String>, String>;
    fn read(&self, account: &str) -> Result<Option<String>, String>;
    /// Deletes the entry; one that is not there is fine.
    fn delete(&self, account: &str) -> Result<(), String>;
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
        vault.sealed.read()?;
        vault.move_in()?;
        Ok(vault)
    }

    /// Moves every entry of the old store into the file.
    fn move_in(&self) -> Result<(), String> {
        for account in self.old.accounts()? {
            let Some(secret) = self.old.read(&account)? else {
                continue;
            };
            self.write(&account, &secret)?;
            self.old.delete(&account)?;
        }
        Ok(())
    }

    /// Writes the entry, and reads the file again to see that it is there.
    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        self.sealed.edit(|map| {
            map.insert(account.to_string(), secret.to_string());
        })?;
        match self.sealed.read()?.get(account) {
            Some(saved) if saved == secret => Ok(()),
            _ => Err("Nexus could not read back what it saved.".into()),
        }
    }

    pub fn try_get(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.sealed.read()?.remove(account))
    }

    pub fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        self.write(account, secret)
    }

    pub fn delete(&self, account: &str) -> Result<(), String> {
        self.sealed.edit(|map| {
            map.remove(account);
        })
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
    struct Old(Arc<Mutex<BTreeMap<String, String>>>);

    impl Old {
        fn put(&self, account: &str, secret: &str) {
            self.0.lock().expect("lock").insert(account.into(), secret.into());
        }

        fn has(&self) -> Vec<String> {
            self.0.lock().expect("lock").keys().cloned().collect()
        }
    }

    impl OldStore for Old {
        fn accounts(&self) -> Result<Vec<String>, String> {
            Ok(self.has())
        }

        fn read(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().expect("lock").get(account).cloned())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.0.lock().expect("lock").remove(account);
            Ok(())
        }
    }

    fn open(dir: &Path, old: &Old, seal: impl Seal + 'static) -> Result<EngineVault, String> {
        EngineVault::open(dir.join(FILE), Box::new(seal), Box::new(old.clone()))
    }

    #[test]
    fn every_old_entry_moves_and_a_change_is_saved() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Old::default();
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
        let old = Old::default();
        old.put("a", "value");
        assert!(open(dir.path(), &old, Forgets).is_err());
        assert_eq!(old.has(), ["a"]);
    }

    #[test]
    fn a_file_that_does_not_open_stops_the_engine_and_moves_nothing() {
        let dir = tempfile::tempdir().expect("a folder");
        let old = Old::default();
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

    /// The real Credential Manager, on GitHub's Windows machine only: entries that this test makes and deletes.
    #[cfg(windows)]
    #[test]
    fn only_the_entries_under_the_engines_name_move() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("Skipped: it changes the real Credential Manager.");
            return;
        }
        let name = format!("nexus.test.{}", uuid::Uuid::new_v4().simple());
        let entry = |name: &str, account: &str| keyring::Entry::new(name, account).expect("an entry");
        let (longer, other) = (format!("their.{name}"), format!("{name}.other"));
        entry(&name, "mcp.servers").set_password("ours").expect("save");
        for theirs in [&longer, &other] {
            entry(theirs, "a").set_password("theirs").expect("save");
        }
        let dir = tempfile::tempdir().expect("a folder");
        let old = CredentialManager { name: name.clone() };
        let vault = EngineVault::open(
            dir.path().join(FILE),
            Box::new(crate::sealed_vault::Dpapi),
            Box::new(old),
        );
        let moved = vault.and_then(|vault| vault.try_get("mcp.servers"));
        let left = entry(&name, "mcp.servers").get_password();
        let untouched = [&longer, &other].map(|theirs| entry(theirs, "a").get_password().ok());
        for (name, account) in [(&name, "mcp.servers"), (&longer, "a"), (&other, "a")] {
            let _ = entry(name, account).delete_credential();
        }
        assert_eq!(moved, Ok(Some("ours".into())));
        assert!(matches!(left, Err(keyring::Error::NoEntry)));
        assert_eq!(untouched, [Some("theirs".to_string()), Some("theirs".to_string())]);
    }
}
