//! The one way to change `settings.json`. The app and its background service both do, at the same time, and neither
//! may lose a change of the other. So a change:
//!
//! 1. holds the file's lock (`settings.json.lock`), across threads and processes. It waits for the lock in turn
//!    (`settings.json.lock.turn`), so a writer that saves again and again cannot keep it from another,
//! 2. reads the file again under it, so it starts from what the other writer last saved,
//! 3. writes only the values it changed. Every other value stays as the file has it, those this build does not know
//!    too: the app and the service can be of different versions.
//!
//! A file that does not read is left alone. The new text replaces the file in one rename, so a reader takes no lock.
//!
//! Apps from before this module take the same lock and read again under it, so they lose no value they know. They give
//! up on the lock after 500 ms and write without it: nothing slow may run in the service's change.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::settings::{Settings, migrate_gateway, read_settings};

/// How long a change waits for another process's.
const WAIT: Duration = Duration::from_secs(2);

/// Changes of this process run one after the other.
static CHANGES: Mutex<()> = Mutex::new(());

/// Whether a change goes on where the file system has no locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// No: the change is refused.
    Needed,
    /// Yes, for the app that owns the settings. A service on such a computer writes nothing, so the app is alone.
    IfPossible,
}

/// The settings at one path, for a process that shares them with the app: its background service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFile {
    pub path: PathBuf,
}

impl SettingsFile {
    /// The saved settings; the defaults when there are none, or when the file does not read.
    pub fn load(&self) -> Settings {
        crate::settings::load(&self.path)
    }

    /// [`change`], never without the lock: the app is connected too.
    pub fn change<T>(&self, change: impl FnOnce(&mut Settings) -> Result<T, String>) -> Result<(Settings, T), String> {
        self::change(&self.path, Lock::Needed, change)
    }

    /// [`change_with_rollback`], never without the lock.
    pub fn change_with_rollback<T, F: FnOnce() -> Result<(), String>>(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<(T, F), String>,
    ) -> Result<(Settings, T), String> {
        self::change_with_rollback(&self.path, Lock::Needed, change)
    }
}

/// Changes the settings at `path`. `change` checks its input first, and refuses with a reason for the person: then
/// nothing is saved. Answers the settings as saved, and what `change` answered.
pub fn change<T>(
    path: &Path,
    lock: Lock,
    change: impl FnOnce(&mut Settings) -> Result<T, String>,
) -> Result<(Settings, T), String> {
    change_with_rollback(path, lock, |settings| Ok((change(settings)?, || Ok(()))))
}

/// [`change`], with an undo of what `change` wrote elsewhere. It runs under the same lock when the file cannot be
/// saved.
pub fn change_with_rollback<T, F: FnOnce() -> Result<(), String>>(
    path: &Path,
    lock: Lock,
    change: impl FnOnce(&mut Settings) -> Result<(T, F), String>,
) -> Result<(Settings, T), String> {
    let _one = CHANGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(folder) = path.parent() {
        nexus_client::config::create_private_dir(folder)
            .map_err(|_| "Could not create the settings folder. Check folder permissions and retry.")?;
    }
    let _held = match (hold(path, WAIT), lock) {
        (Ok(held), _) => Some(held),
        (Err(Unlocked::Impossible(_)), Lock::IfPossible) => None,
        (Err(unlocked), _) => return Err(unlocked.reason()),
    };
    write(path, change)
}

/// Saves the move of a Gateway on a retired host. A reader calls it, so it waits for nobody: the next change saves the
/// move when this one cannot.
pub(crate) fn save_moved_gateway(path: &Path) {
    let _one: MutexGuard<'_, ()> = match CHANGES.try_lock() {
        Ok(one) => one,
        Err(_) => return,
    };
    if let Ok(_held) = hold(path, Duration::ZERO) {
        let _ = write(path, |_| Ok(((), || Ok(()))));
    }
}

/// The change itself, under the lock.
fn write<T, F: FnOnce() -> Result<(), String>>(
    path: &Path,
    change: impl FnOnce(&mut Settings) -> Result<(T, F), String>,
) -> Result<(Settings, T), String> {
    let mut settings = read_settings(path)?;
    let mut file = match std::fs::read_to_string(path) {
        Ok(text) => Some(serde_json::from_str(&text).map_err(|error| error.to_string())?),
        Err(_) => None,
    };
    let value = |settings: &Settings| serde_json::to_value(settings).map_err(|error| error.to_string());
    let before = value(&settings)?;
    migrate_gateway(&mut settings);
    let (answer, rollback) = change(&mut settings)?;
    let after = value(&settings)?;
    if before == after && file.is_some() {
        return Ok((settings, answer));
    }
    let file = file.get_or_insert_with(|| Value::Object(serde_json::Map::new()));
    put_changes(file, &before, &after);
    let text = serde_json::to_string_pretty(&*file).map_err(|error| error.to_string())?;
    if let Err(error) = crate::atomic_file::write_atomic_private(path, format!("{text}\n").as_bytes()) {
        let mut message = format!("Could not save the settings: {error}");
        if let Err(problem) = rollback() {
            message.push_str(&format!(". {problem}"));
        }
        return Err(message);
    }
    Ok((settings, answer))
}

/// Puts into `file` what differs between `before` and `after`: object by object, and entry by entry in a list.
fn put_changes(file: &mut Value, before: &Value, after: &Value) {
    match (&mut *file, before, after) {
        (Value::Object(file), Value::Object(before), Value::Object(after)) => {
            for key in before.keys().filter(|key| !after.contains_key(*key)) {
                file.remove(key);
            }
            for (key, value) in after {
                match (file.get_mut(key), before.get(key)) {
                    (_, Some(old)) if old == value => {}
                    (Some(kept), Some(old)) => put_changes(kept, old, value),
                    _ => {
                        file.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        // With another length, an entry of the file did not read, and nothing says which.
        (Value::Array(file), Value::Array(before), Value::Array(after)) if file.len() == before.len() => {
            put_list(file, before, after);
        }
        _ => *file = after.clone(),
    }
}

/// Each entry of `before` is the entry of `file` at its place. An unchanged one stays as the file has it, wherever it
/// moves. One changed in place keeps what this build does not know of it.
fn put_list(file: &mut Vec<Value>, before: &[Value], after: &[Value]) {
    let mut kept: Vec<Option<Value>> = std::mem::take(file).into_iter().map(Some).collect();
    let unchanged: Vec<Option<Value>> = after
        .iter()
        .map(|value| {
            let at = (0..before.len()).find(|at| kept[*at].is_some() && before[*at] == *value)?;
            kept[at].take()
        })
        .collect();
    let same_places = before.len() == after.len();
    file.extend(
        unchanged
            .into_iter()
            .zip(after)
            .enumerate()
            .map(|(at, (entry, value))| {
                entry.unwrap_or_else(|| match kept.get_mut(at).and_then(Option::take) {
                    Some(mut old) if same_places => {
                        put_changes(&mut old, &before[at], value);
                        old
                    }
                    _ => value.clone(),
                })
            }),
    );
}

/// Why the lock is not held.
enum Unlocked {
    /// Another process changes the settings now.
    Busy,
    /// The lock file cannot be opened, or the file system has no locks.
    Impossible(std::io::Error),
}

impl Unlocked {
    fn reason(self) -> String {
        match self {
            Unlocked::Busy => "Another process is updating settings. Try again in a moment.".into(),
            Unlocked::Impossible(error) => {
                format!("Could not lock settings. Check folder permissions and retry. {error}")
            }
        }
    }
}

/// The lock of the file at `path`, until the answer is dropped.
///
/// A wait queues in the OS for the lock. It does not poll: a writer that saves again and again takes the lock back
/// at once, so a poll can miss every moment it is free, and its change fails after `wait`.
///
/// The OS queue alone is not enough. macOS does not give a freed lock to the one that waits, so a writer that takes it
/// again at once can keep it for good. So a change that can wait first holds its turn (`settings.json.lock.turn`) and
/// gives the turn back once it holds the lock. While one waits for the lock, it holds the turn, and the writer waits
/// behind it for the turn.
fn hold(path: &Path, wait: Duration) -> Result<File, Unlocked> {
    if wait.is_zero() {
        return take(beside(path, ".lock"), wait);
    }
    let start = Instant::now();
    let _turn = take(beside(path, ".lock.turn"), wait)?;
    take(beside(path, ".lock"), wait.saturating_sub(start.elapsed()))
}

/// The path of a file next to `path`, with `suffix` added to its name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The lock of the file `name`, waiting at most `wait` for it.
fn take(name: PathBuf, wait: Duration) -> Result<File, Unlocked> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(name)
        .map_err(Unlocked::Impossible)?;
    match lock.try_lock() {
        Ok(()) => return Ok(lock),
        Err(TryLockError::WouldBlock) if !wait.is_zero() => {}
        Err(TryLockError::WouldBlock) => return Err(Unlocked::Busy),
        Err(TryLockError::Error(error)) => return Err(Unlocked::Impossible(error)),
    }
    // The OS call cannot time out, so a thread makes it. After `wait` that thread still waits, and when it gets the
    // lock nobody receives it: the file closes there, and the lock is free again.
    let (send, taken) = mpsc::sync_channel(1);
    let waiting = std::thread::Builder::new().name("settings lock".into()).spawn(move || {
        let held = lock.lock().map(|()| lock);
        let _ = send.send(held);
    });
    if waiting.is_err() {
        return Err(Unlocked::Busy);
    }
    match taken.recv_timeout(wait) {
        Ok(held) => held.map_err(Unlocked::Impossible),
        Err(_) => Err(Unlocked::Busy),
    }
}

#[cfg(test)]
#[path = "settings_file_tests.rs"]
mod tests;
