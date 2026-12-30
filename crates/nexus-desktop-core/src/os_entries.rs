//! Every save and delete that Nexus makes in the computer's own credential store goes through here.
//!
//! Windows keeps all the entries of a person together. When two programs change their own entries at the same time, one
//! can put back what the other just replaced or deleted, although Windows said that the change worked. So on Windows:
//!
//! - **A change is looked at again** for a moment, and made again when the earlier value is back ([`settle`]).
//! - **It fails in words for the person** when the earlier value comes back each time ([`ComesBack`]).
//! - **The programs of Nexus take turns** ([`turn`]). Another program does not know the turns, so the looks stay.

#[cfg(any(test, windows))]
use std::fs::{File, TryLockError};
#[cfg(any(test, windows))]
use std::path::Path;
#[cfg(any(test, windows))]
use std::time::{Duration, Instant};

/// When a change is looked at again. The waits are short, since a caller waits for them.
#[cfg(any(test, windows))]
const LOOKS: [Duration; 3] = [
    Duration::from_millis(20),
    Duration::from_millis(40),
    Duration::from_millis(80),
];

/// How often a change is made before it counts as failed.
#[cfg(any(test, windows))]
const TRIES: usize = 5;

/// The earlier value came back after each try.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ComesBack;

impl std::fmt::Display for ComesBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Another program keeps changing saved values at the same time. Wait a minute, then try again.")
    }
}

impl std::error::Error for ComesBack {}

/// Whether `error` is [`ComesBack`].
pub(crate) fn comes_back(error: &keyring::Error) -> bool {
    matches!(error, keyring::Error::PlatformFailure(cause) if cause.is::<ComesBack>())
}

/// `error` for the person: [`ComesBack`] without the store's own words before it.
pub(crate) fn said(error: &keyring::Error) -> String {
    match comes_back(error) {
        true => ComesBack.to_string(),
        false => error.to_string(),
    }
}

/// Makes `change` until the entry no longer has the value from before it. `wanted` is the value after the change: none
/// for a delete. An entry with a third value was saved by someone else since, and it stays.
#[cfg(any(test, windows))]
fn settle(
    wanted: Option<&str>,
    read: impl Fn() -> keyring::Result<Option<String>>,
    change: impl Fn() -> keyring::Result<()>,
    wait: impl Fn(Duration),
) -> keyring::Result<()> {
    let before = read()?;
    if before.is_none() && wanted.is_none() {
        return Ok(());
    }
    for _ in 0..TRIES {
        change()?;
        let mut came_back = false;
        for look in LOOKS {
            wait(look);
            let now = read()?;
            if now.as_deref() != wanted && now == before {
                came_back = true;
                break;
            }
        }
        if !came_back {
            return Ok(());
        }
    }
    Err(keyring::Error::PlatformFailure(Box::new(ComesBack)))
}

#[cfg(windows)]
fn read(entry: &keyring::Entry) -> keyring::Result<Option<String>> {
    match entry.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        // Another program's value under our name: it is there, and it is compared only.
        Err(keyring::Error::BadEncoding(bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) => Err(error),
    }
}

/// How long a change waits for its turn. A turn takes a fifth of a second, or a second when each try fails.
#[cfg(any(test, windows))]
const TURN: Duration = Duration::from_secs(3);

/// Holds the turn of this computer's person for one change, until the answer is dropped. None: no turn came in time, or
/// the file does not open. The change goes on then, since [`settle`] looks at it again anyway.
#[cfg(windows)]
fn turn() -> Option<File> {
    let folder = crate::settings::config_dir()?;
    std::fs::create_dir_all(&folder).ok()?;
    turn_in(&folder.join("credential-manager.lock"), TURN)
}

#[cfg(any(test, windows))]
fn turn_in(path: &Path, wait: Duration) -> Option<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .ok()?;
    let until = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

pub(crate) fn save(service: &str, account: &str, secret: &str) -> keyring::Result<()> {
    let entry = keyring::Entry::new(service, account)?;
    #[cfg(windows)]
    {
        let _turn = turn();
        settle(
            Some(secret),
            || read(&entry),
            || entry.set_password(secret),
            std::thread::sleep,
        )
    }
    #[cfg(not(windows))]
    entry.set_password(secret)
}

/// Deletes the entry; one that is not there is fine.
pub(crate) fn delete(service: &str, account: &str) -> keyring::Result<()> {
    let entry = keyring::Entry::new(service, account)?;
    let delete = || match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error),
    };
    #[cfg(windows)]
    {
        let _turn = turn();
        settle(None, || read(&entry), delete, std::thread::sleep)
    }
    #[cfg(not(windows))]
    delete()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// One entry. After each of the next `returns` changes, the value from before that change is back at the second
    /// look.
    struct Entry {
        value: RefCell<Option<String>>,
        earlier: RefCell<Option<String>>,
        returns: Cell<usize>,
        looks: Cell<usize>,
        changes: Cell<usize>,
    }

    impl Entry {
        fn new(value: Option<&str>, returns: usize) -> Self {
            Self {
                value: RefCell::new(value.map(str::to_owned)),
                earlier: RefCell::default(),
                returns: Cell::new(returns),
                looks: Cell::default(),
                changes: Cell::default(),
            }
        }

        fn change_to(&self, wanted: Option<&str>) -> keyring::Result<()> {
            settle(
                wanted,
                || Ok(self.value.borrow().clone()),
                || {
                    *self.earlier.borrow_mut() = self.value.replace(wanted.map(str::to_owned));
                    self.looks.set(0);
                    self.changes.set(self.changes.get() + 1);
                    Ok(())
                },
                |_| {
                    self.looks.set(self.looks.get() + 1);
                    if self.looks.get() == 2 && self.returns.get() > 0 {
                        self.returns.set(self.returns.get() - 1);
                        *self.value.borrow_mut() = self.earlier.borrow().clone();
                    }
                },
            )
        }

        fn value(&self) -> Option<String> {
            self.value.borrow().clone()
        }
    }

    #[test]
    fn a_change_is_made_again_when_the_earlier_value_is_back() {
        for wanted in [None, Some("new")] {
            let entry = Entry::new(Some("old"), 2);
            entry.change_to(wanted).expect("changed");
            assert_eq!(entry.value().as_deref(), wanted);
            assert_eq!(entry.changes.get(), 3);
        }
        let entry = Entry::new(None, 1);
        entry.change_to(Some("first")).expect("saved");
        assert_eq!(entry.value().as_deref(), Some("first"));
    }

    #[test]
    fn a_change_that_never_stays_fails_in_words_for_the_person() {
        let entry = Entry::new(Some("old"), usize::MAX);
        let error = entry.change_to(None).expect_err("it is still there");
        assert_eq!(entry.changes.get(), TRIES);
        assert!(comes_back(&error));
        assert_eq!(
            said(&error),
            "Another program keeps changing saved values at the same time. Wait a minute, then try again."
        );
    }

    #[test]
    fn a_value_that_someone_else_saved_since_stays() {
        for wanted in [None, Some("new")] {
            let value = RefCell::new(Some("old".to_owned()));
            let changes = Cell::new(0);
            settle(
                wanted,
                || Ok(value.borrow().clone()),
                || {
                    *value.borrow_mut() = wanted.map(str::to_owned);
                    changes.set(changes.get() + 1);
                    Ok(())
                },
                |_| *value.borrow_mut() = Some("theirs".into()),
            )
            .expect("changed");
            assert_eq!((value.take().as_deref(), changes.get()), (Some("theirs"), 1));
        }
    }

    #[test]
    fn nothing_waits_for_an_entry_that_is_not_there() {
        settle(None, || Ok(None), || panic!("nothing to delete"), |_| panic!("no wait")).expect("nothing to do");
    }

    #[test]
    fn one_change_at_a_time_and_none_waits_for_ever() {
        let dir = tempfile::tempdir().expect("a folder");
        let path = dir.path().join("turn.lock");
        let first = turn_in(&path, TURN).expect("a turn");
        assert!(turn_in(&path, Duration::from_millis(30)).is_none(), "the first has it");
        drop(first);
        assert!(turn_in(&path, TURN).is_some());
    }
}
