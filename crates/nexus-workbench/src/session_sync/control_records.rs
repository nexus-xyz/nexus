//! Who controlled this computer, as every runner on it recorded it. Each runner keeps its own record in its own store
//! (`code_control_devices`, `control_storage.rs`): the desktop app in its store, `nexus claude` and `nexus codex` runs in
//! the CLI's session log, and `nexus devices serve` in its own store. A listing that names who controlled this computer
//! (`nexus devices list`, the desktop's Settings › Devices) reads the others' files here: read only, a bounded number of
//! rows, and nothing when a file is missing, busy or from before the record.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::Identity;

/// The CLI's session log in its config folder: `nexus claude` and `nexus codex` runs, and the Phone control switch.
pub const CLI_LOG_FILE: &str = "session-log.sqlite3";
/// `nexus devices serve`'s folder in the CLI's config folder, and its store there.
pub const SERVE_DIR: &str = "computer";
pub const SERVE_STORE_FILE: &str = "sessions.sqlite3";
/// The most rows one file gives. A runner keeps at most 64 devices per account.
const ROWS: i64 = 512;
/// How long a read waits for a runner that is writing its file.
const BUSY: Duration = Duration::from_millis(250);

/// The CLI's config folder, as the CLI finds it: the folder of `NEXUS_CONFIG`, else `~/.nexus/factory`.
pub fn cli_dir(env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let config = nexus_client::config::default_config_path(env);
    config.parent().unwrap_or(Path::new(".")).to_path_buf()
}

/// The CLI's session log in its config folder `dir`.
pub fn cli_log(dir: &Path) -> PathBuf {
    dir.join(CLI_LOG_FILE)
}

/// `nexus devices serve`'s folder in the CLI's config folder `dir`.
pub fn serve_dir(dir: &Path) -> PathBuf {
    dir.join(SERVE_DIR)
}

/// `nexus devices serve`'s store in the CLI's config folder `dir`.
pub fn serve_store(dir: &Path) -> PathBuf {
    serve_dir(dir).join(SERVE_STORE_FILE)
}

/// The files where the CLI's runners on this computer record who controlled it: the session log and `nexus devices
/// serve`'s store. `env` reads the environment (`NEXUS_CONFIG`, `HOME`).
pub fn cli_records(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let dir = cli_dir(env);
    vec![cli_log(&dir), serve_store(&dir)]
}

/// When each device last had something run on this computer, the latest across `files`, read only. With `identity`,
/// only that account's record; with none, every account's, for a listing that names only the person's own devices.
pub fn last_used(files: &[PathBuf], identity: Option<&Identity>) -> HashMap<String, i64> {
    let mut used = HashMap::new();
    for file in files {
        latest(&mut used, last_used_in(file, identity));
    }
    used
}

/// Keeps the later time of each device in `into`.
pub fn latest(into: &mut HashMap<String, i64>, more: HashMap<String, i64>) {
    for (device, at) in more {
        let last = into.entry(device).or_insert(at);
        *last = (*last).max(at);
    }
}

/// One file's record, read only. Empty when the file is missing, cannot be read or keeps no record.
fn last_used_in(path: &Path, identity: Option<&Identity>) -> HashMap<String, i64> {
    if !path.is_file() {
        return HashMap::new();
    }
    let read = || -> rusqlite::Result<HashMap<String, i64>> {
        let db = rusqlite::Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(BUSY)?;
        let (scope, owner) = identity.map(|who| (who.scope.as_str(), who.user.as_str())).unzip();
        let mut query = db.prepare(
            "select device_id,max(last_used) from code_control_devices
             where (?1 is null or (scope=?1 and owner=?2))
             group by device_id order by max(last_used) desc limit ?3",
        )?;
        let rows = query.query_map(rusqlite::params![scope, owner, ROWS], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        rows.collect()
    };
    read().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn identity(scope: &str, user: &str) -> Identity {
        Identity {
            scope: scope.into(),
            user: user.into(),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("nexus-control-records-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("folder");
        root
    }

    #[test]
    fn the_cli_files_are_where_the_cli_keeps_them() {
        let env = |name: &str| (name == "HOME").then(|| "/h".to_string());
        assert_eq!(cli_dir(&env), PathBuf::from("/h/.nexus/factory"));
        assert_eq!(
            cli_records(&env),
            [
                PathBuf::from("/h/.nexus/factory/session-log.sqlite3"),
                PathBuf::from("/h/.nexus/factory/computer/sessions.sqlite3")
            ]
        );
        let moved = |name: &str| (name == "NEXUS_CONFIG").then(|| "/x/config.json".to_string());
        assert_eq!(cli_dir(&moved), PathBuf::from("/x"));
    }

    #[test]
    fn reads_the_latest_use_across_the_files_for_one_account_or_all() {
        let root = folder("latest");
        let (log, serve) = (cli_log(&root), serve_store(&root));
        std::fs::create_dir_all(serve_dir(&root)).expect("serve folder");
        let me = identity("gw|org", "person");
        {
            let log = Store::open(&log).expect("log");
            log.control_used(&me, "dev_phone", Some("thread"), 5).expect("used");
            log.control_used(&me, "dev_tablet", None, 30).expect("used");
            log.control_used(&identity("gw|other", "person"), "dev_other", None, 99)
                .expect("used");
            let serve = Store::open(&serve).expect("serve");
            serve.control_used(&me, "dev_phone", None, 20).expect("used");
            serve
                .control_used(&identity("gw|org", "someone"), "dev_phone", None, 50)
                .expect("used");
        }
        let missing = root.join("missing.sqlite3");
        let files = [log.clone(), serve.clone(), missing.clone()];
        assert_eq!(
            last_used(&files, Some(&me)),
            HashMap::from([("dev_phone".to_string(), 20), ("dev_tablet".to_string(), 30)]),
            "the account's own record, the latest of each device"
        );
        assert_eq!(
            last_used(&files, None),
            HashMap::from([
                ("dev_phone".to_string(), 50),
                ("dev_tablet".to_string(), 30),
                ("dev_other".to_string(), 99)
            ])
        );
        assert!(!missing.exists(), "a read makes no file");
        assert!(last_used(&[missing], Some(&me)).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_from_before_the_record_or_not_a_store_reads_as_none() {
        let root = folder("old");
        let old = root.join("old.sqlite3");
        rusqlite::Connection::open(&old)
            .expect("old file")
            .execute_batch("create table threads(id text primary key);")
            .expect("old schema");
        let junk = root.join("junk.sqlite3");
        std::fs::write(&junk, b"not a database").expect("junk");
        assert!(last_used(&[old, junk], None).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_read_never_writes_the_file() {
        let root = folder("read-only");
        let path = root.join("sessions.sqlite3");
        Store::open(&path)
            .expect("store")
            .control_used(&identity("gw|org", "person"), "dev_phone", None, 7)
            .expect("used");
        let before = std::fs::read(&path).expect("bytes");
        assert_eq!(last_used(std::slice::from_ref(&path), None).get("dev_phone"), Some(&7));
        assert_eq!(std::fs::read(&path).expect("bytes"), before);
        let _ = std::fs::remove_dir_all(root);
    }
}
