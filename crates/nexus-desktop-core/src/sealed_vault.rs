//! Windows, with the agent sandbox on (`crate::agent_sandbox`): the secrets in a sealed file, out of Credential
//! Manager. Any process of the person's can read a Credential Manager entry, a restricted one too. The file sits in a
//! folder that restricted processes cannot read, and its bytes are sealed for the person (DPAPI, `crate::dpapi`), so a
//! copy of the file is of no use elsewhere.
//!
//! - **The file is the newest.** Every write goes to the file and then removes the entry from the old store.
//! - **Except for what an earlier Nexus saved in the old store since**, with the sandbox off: that value moves in over
//!   the file's.
//! - **An old entry moves on its first read.** It is written to the file first, and removed from the old store only
//!   once that write succeeded.
//! - **An entry moves once.** Windows can put a deleted entry back (`crate::os_entries`). The file remembers what moved
//!   ([`SealedFile::take_in`]), so an old value that is back is deleted again, and never read as the person's.
//! - Turning the switch off again leaves the file in use, so the person stays signed in.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::secrets::Vault;

/// Seals and opens the file's bytes.
pub trait Seal: Send + Sync {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String>;
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String>;
}

/// The person's DPAPI key.
#[cfg(windows)]
pub struct Dpapi;

#[cfg(windows)]
impl Seal for Dpapi {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        crate::dpapi::protect(plain).map_err(|error| format!("Windows did not seal the sign-in: {error}"))
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
        crate::dpapi::unprotect(sealed).map_err(|error| format!("Windows did not open the saved sign-in: {error}"))
    }
}

pub(crate) type Map = BTreeMap<String, String>;

/// The file's own entry: for each account, what it knows of the old store: the mark ([`mark`]) of the last value that
/// left it, [`EMPTY`] or [`UNREAD`]. An account that only an earlier Nexus saved has none. It is one of the map's entries,
/// so an earlier Nexus still reads the file, and keeps it.
const MOVED: &str = "nexus: moved from the old store";

/// The old store had nothing, so what is there later was saved since.
const EMPTY: &str = "empty";
/// The old store did not answer at the last change, so what is there at the next look is older than that change.
const UNREAD: &str = "unread";

fn moved(map: &Map) -> Map {
    map.get(MOVED)
        .and_then(|saved| serde_json::from_str(saved).ok())
        .unwrap_or_default()
}

/// Whether `secret`, which the old store has now, was saved there after the last change in the file. When the file
/// does not know, its own value stays.
fn is_new(map: &Map, account: &str, secret: &str) -> bool {
    match moved(map).get(account).map(String::as_str) {
        Some(UNREAD) => false,
        Some(known) => known != mark(secret),
        None => !map.contains_key(account),
    }
}

/// The value after `newer` came from the old store. Some accounts have a whole list in one value,
/// `{"<server>": {"<name>": "<value>"}}`. A Nexus that did not see the file saved only its own part of the list, so what
/// the file has besides stays.
fn joined(saved: Option<&String>, newer: &str) -> String {
    type List = BTreeMap<String, Map>;
    let list = |text: &str| serde_json::from_str::<List>(text).ok();
    let Some((mut all, newer_list)) = saved.and_then(|saved| list(saved)).zip(list(newer)) else {
        return newer.to_string();
    };
    for (name, values) in newer_list {
        all.entry(name).or_default().extend(values);
    }
    serde_json::to_string(&all).unwrap_or_else(|_| newer.to_string())
}

/// Whether the file has yet to see what the old store has for `account`.
fn is_open(map: &Map, account: &str) -> bool {
    match moved(map).get(account) {
        Some(known) => known == UNREAD,
        None => map.contains_key(account),
    }
}

fn remember(map: &mut Map, account: &str, known: &str) {
    let mut moved = moved(map);
    moved.insert(account.to_string(), known.to_string());
    if let Ok(moved) = serde_json::to_string(&moved) {
        map.insert(MOVED.to_string(), moved);
    }
}

/// Tells a value from another without the value.
fn mark(secret: &str) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(secret.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The store that had the secrets before the file.
pub trait Old: Send + Sync {
    /// What the store has now.
    fn read(&self, account: &str) -> Result<Option<String>, String>;
    /// Deletes the entry; one that is not there is fine.
    fn delete(&self, account: &str) -> Result<(), String>;
}

impl Old for Vault {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        self.try_get_now(account)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        Vault::delete(self, account)
    }
}

/// Serializes the read-modify-write of the sealed file in this process.
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The sealed file: a map from account to secret.
pub(crate) struct SealedFile {
    pub(crate) file: PathBuf,
    pub(crate) seal: Box<dyn Seal>,
}

impl SealedFile {
    /// The entries: none when the file is not there, an `Err` for anything else, so an unreadable file never reads as
    /// an empty one that the next write replaces.
    pub(crate) fn read(&self) -> Result<Map, String> {
        let fail = |error: String| {
            format!(
                "Nexus could not read its saved sign-ins ({}): {error}",
                self.file.display()
            )
        };
        let sealed = match std::fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
            Err(error) => return Err(fail(error.to_string())),
        };
        let plain = self.seal.open(&sealed).map_err(fail)?;
        serde_json::from_slice(&plain).map_err(|error| fail(error.to_string()))
    }

    /// Takes `secret`, which the old store has for `account`, into the file when it [`is_new`], and marks it. The old
    /// entry may go after an `Ok`: the file read back with it.
    fn take_in(&self, account: &str, secret: &str) -> Result<(), String> {
        let mark = mark(secret);
        self.edit(|map| {
            if is_new(map, account, secret) {
                let value = joined(map.get(account), secret);
                map.insert(account.to_string(), value);
            }
            remember(map, account, &mark);
        })?;
        match moved(&self.read()?).get(account) == Some(&mark) {
            true => Ok(()),
            false => Err("Nexus could not read back what it saved.".into()),
        }
    }

    /// Moves what `old` has for `account` now, when it has something. `map` is the file as it was read before.
    pub(crate) fn move_in(&self, map: &Map, account: &str, old: &dyn Old) -> Result<(), String> {
        match old.read(account)? {
            Some(secret) => {
                self.take_in(account, &secret)?;
                old.delete(account)
            }
            None => self.saw_empty(map, account),
        }
    }

    fn saw_empty(&self, map: &Map, account: &str) -> Result<(), String> {
        if !is_open(map, account) {
            return Ok(());
        }
        self.edit(|map| {
            if is_open(map, account) {
                remember(map, account, EMPTY);
            }
        })
    }

    /// The person's change: `value` is the newest for `account` (none: deleted), and what `old` has now is older. The
    /// file gets both in one write, before the old entry goes, so a stop in between loses nothing. `Err`: the file does
    /// not have the change. The inner `Err`: it has, but the old entry did not go.
    pub(crate) fn change(
        &self,
        account: &str,
        value: Option<&str>,
        old: &dyn Old,
    ) -> Result<Result<(), String>, String> {
        let left = old.read(account);
        self.edit(|map| {
            match value {
                Some(value) => map.insert(account.to_string(), value.to_string()),
                None => map.remove(account),
            };
            match &left {
                Ok(Some(secret)) => remember(map, account, &mark(secret)),
                // The mark of a value that left before stays: that value can come back.
                Ok(None) if moved(map).get(account).is_some_and(|known| known != UNREAD) => {}
                Ok(None) => remember(map, account, EMPTY),
                Err(_) => remember(map, account, UNREAD),
            }
        })?;
        if self.read()?.get(account).map(String::as_str) != value {
            return Err("Nexus could not read back what it saved.".into());
        }
        Ok(match left {
            Ok(Some(_)) => old.delete(account),
            Ok(None) => Ok(()),
            Err(error) => Err(error),
        })
    }

    /// The accounts of `map`, the ones that only had an old entry too.
    fn accounts(map: &Map) -> Vec<String> {
        let mut accounts = moved(map);
        accounts.extend(map.iter().map(|(account, secret)| (account.clone(), secret.clone())));
        accounts.remove(MOVED);
        accounts.into_keys().collect()
    }

    /// The accounts whose old entry the file has yet to see.
    pub(crate) fn open_accounts(map: &Map) -> Vec<String> {
        let mut accounts = Self::accounts(map);
        accounts.retain(|account| is_open(map, account));
        accounts
    }

    pub(crate) fn edit(&self, change: impl FnOnce(&mut Map)) -> Result<(), String> {
        let _guard = LOCK.lock().map_err(|_| "sealed vault poisoned".to_string())?;
        let fail = |error: String| format!("Nexus could not save the sign-in: {error}");
        let mut map = self.read()?;
        change(&mut map);
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|error| fail(error.to_string()))?;
        }
        let plain = serde_json::to_vec(&map).map_err(|error| fail(error.to_string()))?;
        let sealed = self.seal.seal(&plain).map_err(fail)?;
        crate::atomic_file::write_atomic_private(&self.file, &sealed).map_err(|error| fail(error.to_string()))
    }
}

pub struct SealedVault {
    sealed: SealedFile,
    /// Where the secrets were before: Credential Manager, through the app's own keychain.
    old: Vault,
}

impl std::fmt::Debug for SealedVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedVault")
            .field("file", &self.sealed.file)
            .finish_non_exhaustive()
    }
}

impl SealedVault {
    pub fn new(file: PathBuf, seal: Box<dyn Seal>, old: Vault) -> Self {
        Self {
            sealed: SealedFile { file, seal },
            old,
        }
    }

    pub fn try_get(&self, account: &str) -> Result<Option<String>, String> {
        let mut map = self.sealed.read()?;
        let old = match self.old.read(account) {
            Ok(old) => old,
            Err(error) => return map.remove(account).map(Some).ok_or(error),
        };
        let settled = match &old {
            Some(secret) => self
                .sealed
                .take_in(account, secret)
                .and_then(|()| self.old.delete(account)),
            None => self.sealed.saw_empty(&map, account),
        };
        if let Err(error) = settled {
            eprintln!("nexus-desktop: sealed vault: the old entry stays as it is for now: {error}");
        }
        match old {
            Some(secret) if is_new(&map, account, &secret) => Ok(Some(joined(map.get(account), &secret))),
            _ => Ok(map.remove(account)),
        }
    }

    pub fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        if let Err(error) = self.sealed.change(account, Some(secret), &self.old)? {
            eprintln!("nexus-desktop: sealed vault: the old entry was not removed: {error}");
        }
        Ok(())
    }

    /// Delete the account in both places. The file goes first and knows the old entry, so a sign-out counts here also
    /// when the old store fails, and no later read moves the old entry back.
    pub fn delete(&self, account: &str) -> Result<(), String> {
        self.sealed.change(account, None, &self.old)?
    }

    /// Whether the file opens. One that is not there yet does.
    pub fn opens(&self) -> bool {
        self.sealed.read().is_ok()
    }

    /// Deletes again what moved out of the old store and is back there.
    pub(crate) fn clear_moved(&self) -> Result<(), String> {
        let map = self.sealed.read()?;
        SealedFile::accounts(&map)
            .iter()
            .try_for_each(|account| self.sealed.move_in(&map, account, &self.old))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;

    /// Reverses the bytes: enough to prove the file is not written in the clear.
    pub(crate) struct Mirror;

    impl Seal for Mirror {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.iter().rev().copied().collect())
        }

        fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
            Ok(sealed.iter().rev().copied().collect())
        }
    }

    fn vault(name: &str) -> (SealedVault, Vault, PathBuf) {
        let dir = std::env::temp_dir().join(format!("nexus-sealed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = Vault::Memory(Arc::default());
        (
            SealedVault::new(dir.join("vault.bin"), Box::new(Mirror), old.clone()),
            old,
            dir,
        )
    }

    #[test]
    fn an_old_entry_moves_into_the_sealed_file_on_its_first_read() {
        let (sealed, old, dir) = vault("move");
        old.set("https://gw", "token-a").expect("old write");
        assert_eq!(sealed.try_get("https://gw").expect("read"), Some("token-a".into()));
        assert_eq!(old.get("https://gw"), None, "the old store no longer has it");
        let bytes = std::fs::read(dir.join("vault.bin")).expect("the file");
        assert!(
            !String::from_utf8_lossy(&bytes).contains("token-a"),
            "sealed, not in the clear"
        );
        assert_eq!(sealed.try_get("https://gw").expect("read"), Some("token-a".into()));
        assert_eq!(sealed.try_get("https://other").expect("read"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn writes_go_to_the_file_and_deletes_reach_both() {
        let (sealed, old, dir) = vault("write");
        old.set("a", "stale").expect("old write");
        sealed.set("a", "fresh").expect("write");
        assert_eq!(old.get("a"), None);
        assert_eq!(sealed.try_get("a").expect("read"), Some("fresh".into()));
        old.set("a", "older copy").expect("old write");
        sealed.delete("a").expect("delete");
        assert_eq!(old.get("a"), None);
        assert_eq!(sealed.try_get("a").expect("read"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_old_entry_that_is_back_is_deleted_again_and_never_read() {
        let (sealed, old, dir) = vault("back");
        old.set("a", "first").expect("old write");
        assert_eq!(sealed.try_get("a").expect("read"), Some("first".into()));
        sealed.set("a", "second").expect("write");
        old.set("a", "first").expect("it is back");
        assert_eq!(sealed.try_get("a").expect("read"), Some("second".into()));
        sealed.clear_moved().expect("clear");
        assert_eq!(old.get("a"), None);
        assert_eq!(sealed.try_get("a").expect("read"), Some("second".into()));

        sealed.delete("a").expect("delete");
        old.set("a", "first").expect("it is back");
        assert_eq!(sealed.try_get("a").expect("read"), None);
        assert_eq!(old.get("a"), None);

        // Saved while the sandbox was off.
        old.set("a", "third").expect("old write");
        assert_eq!(sealed.try_get("a").expect("read"), Some("third".into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_value_saved_with_the_sandbox_off_is_the_newest() {
        let (sealed, old, dir) = vault("newer");
        old.set("a", "first").expect("old write");
        assert_eq!(sealed.try_get("a").expect("read"), Some("first".into()));
        sealed.set("a", "second").expect("write");
        old.set("a", "third").expect("saved with the sandbox off");
        assert_eq!(sealed.try_get("a").expect("read"), Some("third".into()));
        assert_eq!(old.get("a"), None);
        assert_eq!(sealed.try_get("a").expect("read"), Some("third".into()));

        // Before an agent starts too, and once it moved it is an old value like any other.
        old.set("a", "fourth").expect("saved with the sandbox off");
        sealed.clear_moved().expect("clear");
        assert_eq!(old.get("a"), None);
        sealed.set("a", "fifth").expect("write");
        old.set("a", "fourth").expect("it is back");
        assert_eq!(sealed.try_get("a").expect("read"), Some("fifth".into()));
        assert_eq!(old.get("a"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An old store that fails while `down`, and keeps its entry.
    #[derive(Clone, Default)]
    struct Fails {
        saved: Arc<std::sync::Mutex<Option<String>>>,
        down: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Fails {
        fn put(&self, secret: &str) {
            *self.saved.lock().expect("lock") = Some(secret.into());
        }

        fn has(&self) -> Option<String> {
            self.saved.lock().expect("lock").clone()
        }

        fn down(&self, down: bool) {
            self.down.store(down, std::sync::atomic::Ordering::Relaxed);
        }

        fn answers(&self) -> Result<(), String> {
            match self.down.load(std::sync::atomic::Ordering::Relaxed) {
                true => Err("down".into()),
                false => Ok(()),
            }
        }
    }

    impl Old for Fails {
        fn read(&self, _: &str) -> Result<Option<String>, String> {
            self.answers().map(|()| self.has())
        }

        fn delete(&self, _: &str) -> Result<(), String> {
            self.answers().map(|()| *self.saved.lock().expect("lock") = None)
        }
    }

    fn file(dir: &std::path::Path) -> SealedFile {
        SealedFile {
            file: dir.join("vault.bin"),
            seal: Box::new(Mirror),
        }
    }

    /// The value after the next look, which also leaves nothing in the old store.
    fn looked(file: &SealedFile, old: &Fails) -> Option<String> {
        file.move_in(&file.read().expect("read"), "a", old).expect("look");
        assert_eq!(old.has(), None);
        file.read().expect("read").remove("a")
    }

    #[test]
    fn a_change_stays_when_the_old_store_fails_and_then_works_again() {
        for value in [Some("new"), None] {
            let dir = tempfile::tempdir().expect("a folder");
            let (file, old) = (file(dir.path()), Fails::default());
            old.put("first");
            assert_eq!(looked(&file, &old).as_deref(), Some("first"));
            old.put("other");
            old.down(true);
            assert!(file.change("a", value, &old).expect("the file has it").is_err());
            old.down(false);
            assert_eq!(looked(&file, &old).as_deref(), value);
            // From here on the file knows the old store again.
            old.put("since");
            assert_eq!(looked(&file, &old).as_deref(), Some("since"));
        }
    }

    #[test]
    fn after_a_look_at_an_empty_old_store_what_is_saved_there_is_newer() {
        for value in [Some("new"), None] {
            let dir = tempfile::tempdir().expect("a folder");
            let (file, old) = (file(dir.path()), Fails::default());
            old.down(true);
            assert!(file.change("a", value, &old).expect("the file has it").is_err());
            old.down(false);
            assert_eq!(looked(&file, &old).as_deref(), value);
            old.put("since");
            assert_eq!(looked(&file, &old).as_deref(), Some("since"));
        }
    }

    #[test]
    fn a_change_stays_beside_a_different_old_entry() {
        for value in [Some("new"), None] {
            let dir = tempfile::tempdir().expect("a folder");
            let (file, old) = (file(dir.path()), Fails::default());
            old.put("first");
            assert_eq!(looked(&file, &old).as_deref(), Some("first"));
            old.put("other");
            file.change("a", value, &old)
                .expect("the file has it")
                .expect("the old entry went");
            assert_eq!(looked(&file, &old).as_deref(), value);
            old.put("other");
            assert_eq!(looked(&file, &old).as_deref(), value, "it is back");
        }
    }

    #[test]
    fn a_sign_in_with_the_sandbox_off_is_newer_when_nothing_ever_moved() {
        let (sealed, old, dir) = vault("never");
        sealed.set("a", "first").expect("write");
        old.set("a", "second").expect("saved with the sandbox off");
        assert_eq!(sealed.try_get("a").expect("read"), Some("second".into()));
        sealed.delete("a").expect("delete");
        old.set("a", "second").expect("it is back");
        sealed.clear_moved().expect("clear");
        assert_eq!(sealed.try_get("a").expect("read"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_of_an_earlier_nexus_keeps_its_value_until_the_old_store_was_seen() {
        for looks_first in [false, true] {
            let (sealed, old, dir) = vault("before");
            let save = |map: &mut Map| {
                map.insert("a".into(), "file".into());
            };
            sealed.sealed.edit(save).expect("as an earlier Nexus saves");
            if looks_first {
                sealed.clear_moved().expect("clear");
            }
            old.set("a", "other").expect("old write");
            let expected = if looks_first { "other" } else { "file" };
            assert_eq!(sealed.try_get("a").expect("read"), Some(expected.into()));
            assert_eq!(old.get("a"), None);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_list_from_the_old_store_joins_the_files_list() {
        let (sealed, old, dir) = vault("list");
        let first = r#"{"one":{"A":"1","B":"2"},"two":{"C":"3"}}"#;
        sealed.set("mcp-servers", first).expect("write");
        // An earlier Nexus saw an empty old store.
        old.set("mcp-servers", r#"{"one":{"A":"new"},"three":{"D":"4"}}"#)
            .expect("old write");
        let all = r#"{"one":{"A":"new","B":"2"},"three":{"D":"4"},"two":{"C":"3"}}"#;
        assert_eq!(sealed.try_get("mcp-servers").expect("read"), Some(all.into()));
        assert_eq!(sealed.try_get("mcp-servers").expect("read"), Some(all.into()));
        assert_eq!(old.get("mcp-servers"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_old_value_that_is_back_after_two_changes_is_not_the_newest() {
        let (sealed, old, dir) = vault("two");
        old.set("a", "first").expect("old write");
        // It never moved: the change marks it as older.
        sealed.set("a", "second").expect("write");
        sealed.set("a", "third").expect("write");
        old.set("a", "first").expect("it is back");
        assert_eq!(sealed.try_get("a").expect("read"), Some("third".into()));
        assert_eq!(old.get("a"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_earlier_nexus_reads_the_file_and_keeps_what_moved() {
        let (sealed, old, dir) = vault("earlier");
        old.set("a", "first").expect("old write");
        sealed.try_get("a").expect("read");
        let bytes = Mirror
            .open(&std::fs::read(dir.join("vault.bin")).expect("the file"))
            .expect("open");
        let mut map: BTreeMap<String, String> = serde_json::from_slice(&bytes).expect("a flat map");
        assert_eq!(map.remove("a").as_deref(), Some("first"));
        let bytes = Mirror.seal(&serde_json::to_vec(&map).expect("json")).expect("seal");
        std::fs::write(dir.join("vault.bin"), bytes).expect("write");
        old.set("a", "first").expect("it is back");
        assert_eq!(sealed.try_get("a").expect("read"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unreadable_file_is_an_error_not_an_empty_vault() {
        let (sealed, _old, dir) = vault("broken");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("vault.bin"), b"not json").expect("write");
        assert!(sealed.try_get("a").is_err());
        assert!(
            sealed.set("a", "b").is_err(),
            "a write never replaces what it could not read"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
