//! The file moves of `nexus update` and `nexus update --rollback`. Unix copies the current binary aside, so `lib` is
//! never missing. Windows cannot replace or delete a running `.exe`, only rename it, so each step there is a rename,
//! retried a few times: an antivirus scanner or an indexer often holds a fresh file for a moment.

use std::io;
use std::path::{Path, PathBuf};
#[cfg(any(windows, test))]
use std::time::Duration;

use super::random_hex;

/// A swap that failed. `stranded` is set when the swap moved the old binary and could not move it back: `lib` is
/// missing then, and the old binary is at that path.
#[derive(Debug)]
pub(super) struct SwapError {
    pub error: io::Error,
    pub stranded: Option<PathBuf>,
}

impl From<io::Error> for SwapError {
    fn from(error: io::Error) -> Self {
        Self { error, stranded: None }
    }
}

/// Put the checked new binary (`temp`) in place of `lib`, keeping the current one as `previous` for `--rollback`.
/// Unix keeps a copy aside first, so `lib` is never missing: the last step is one atomic rename.
#[cfg(not(windows))]
pub(super) fn swap_in(temp: &Path, lib: &Path, previous: &Path) -> Result<(), SwapError> {
    let keep = PathBuf::from(format!("{}.{}.tmp", previous.display(), random_hex()));
    std::fs::copy(lib, &keep)?;
    std::fs::rename(&keep, previous).inspect_err(|_| {
        let _ = std::fs::remove_file(&keep);
    })?;
    Ok(std::fs::rename(temp, lib)?)
}

/// The running binary becomes `previous` (in `lib\`, on the same disk), then the new one takes its name. If that
/// fails, the old one gets its name back.
#[cfg(windows)]
pub(super) fn swap_in(temp: &Path, lib: &Path, previous: &Path) -> Result<(), SwapError> {
    swap_in_by_rename(&|from, to| std::fs::rename(from, to), temp, lib, previous)
}

/// `--rollback`'s swap of `lib` and `previous`. `Ok(Some(path))`: the rollback happened, but the binary it replaced
/// could not become `previous` and stays at `path`.
#[cfg(not(windows))]
pub(super) fn swap_back(lib: &Path, previous: &Path) -> Result<Option<PathBuf>, SwapError> {
    let aside = PathBuf::from(format!("{}.{}.tmp", lib.display(), random_hex()));
    let swapped = std::fs::copy(lib, &aside).and_then(|_| std::fs::rename(previous, lib));
    if let Err(error) = swapped {
        let _ = std::fs::remove_file(&aside);
        return Err(error.into());
    }
    Ok(std::fs::rename(&aside, previous).err().map(|_| aside))
}

/// Windows renames the running binary aside instead of copying it, as [`swap_in`] does.
#[cfg(windows)]
pub(super) fn swap_back(lib: &Path, previous: &Path) -> Result<Option<PathBuf>, SwapError> {
    swap_back_by_rename(&|from, to| std::fs::rename(from, to), lib, previous)
}

#[cfg(any(windows, test))]
type Rename<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

/// `rename`, tried up to five times over about a quarter of a second.
#[cfg(any(windows, test))]
fn rename_retrying(rename: Rename, from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match rename(from, to) {
            Err(_) if tries < 5 => {
                std::thread::sleep(Duration::from_millis(25 * tries));
                tries += 1;
            }
            result => return result,
        }
    }
}

#[cfg(any(windows, test))]
fn swap_in_by_rename(rename: Rename, temp: &Path, lib: &Path, previous: &Path) -> Result<(), SwapError> {
    rename_retrying(rename, lib, previous)?;
    let Err(error) = rename_retrying(rename, temp, lib) else {
        return Ok(());
    };
    let restored = rename_retrying(rename, previous, lib);
    Err(SwapError {
        error,
        stranded: restored.err().map(|_| previous.to_path_buf()),
    })
}

#[cfg(any(windows, test))]
fn swap_back_by_rename(rename: Rename, lib: &Path, previous: &Path) -> Result<Option<PathBuf>, SwapError> {
    let aside = PathBuf::from(format!("{}.{}.tmp", lib.display(), random_hex()));
    rename_retrying(rename, lib, &aside)?;
    if let Err(error) = rename_retrying(rename, previous, lib) {
        let restored = rename_retrying(rename, &aside, lib);
        return Err(SwapError {
            error,
            stranded: restored.err().map(|_| aside),
        });
    }
    Ok(rename_retrying(rename, &aside, previous).err().map(|_| aside))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("nexus-swap-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("dir");
            Self(dir)
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)
                .expect("dir")
                .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// A rename that fails, for every try, on the calls whose number (from 1) is in `fail`.
    fn failing<'a>(fail: &'static [usize], calls: &'a Cell<usize>) -> impl Fn(&Path, &Path) -> io::Result<()> + 'a {
        move |from, to| {
            calls.set(calls.get() + 1);
            if fail.contains(&calls.get()) {
                Err(io::Error::other("held"))
            } else {
                std::fs::rename(from, to)
            }
        }
    }

    fn setup(dir: &Dir) -> (PathBuf, PathBuf, PathBuf) {
        let (lib, previous, temp) = (dir.0.join("nexus"), dir.0.join("nexus.previous"), dir.0.join(".new"));
        std::fs::write(&lib, b"old").expect("lib");
        std::fs::write(&temp, b"new").expect("temp");
        (lib, previous, temp)
    }

    #[test]
    fn swaps_in_the_new_binary_and_back() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        swap_in(&temp, &lib, &previous).expect("swap");
        assert_eq!(std::fs::read(&lib).expect("lib"), b"new");
        assert_eq!(std::fs::read(&previous).expect("previous"), b"old");
        assert!(!temp.exists());
        assert_eq!(swap_back(&lib, &previous).expect("rollback"), None);
        assert_eq!(std::fs::read(&lib).expect("lib"), b"old");
        assert_eq!(std::fs::read(&previous).expect("previous"), b"new");
        assert_eq!(dir.files(), ["nexus", "nexus.previous"], "nothing left aside");
    }

    #[test]
    fn the_rename_swap_works_like_the_copy_swap() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        let rename = |from: &Path, to: &Path| std::fs::rename(from, to);
        swap_in_by_rename(&rename, &temp, &lib, &previous).expect("swap");
        assert_eq!(std::fs::read(&lib).expect("lib"), b"new");
        assert_eq!(std::fs::read(&previous).expect("previous"), b"old");
        assert_eq!(swap_back_by_rename(&rename, &lib, &previous).expect("rollback"), None);
        assert_eq!(std::fs::read(&lib).expect("lib"), b"old");
        assert_eq!(std::fs::read(&previous).expect("previous"), b"new");
        assert_eq!(dir.files(), ["nexus", "nexus.previous"]);
    }

    #[test]
    fn a_rename_held_for_a_moment_is_retried() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        let calls = Cell::new(0);
        swap_in_by_rename(&failing(&[1, 2], &calls), &temp, &lib, &previous).expect("swap");
        assert_eq!(std::fs::read(&lib).expect("lib"), b"new");
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn a_failed_swap_in_puts_the_old_binary_back() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        let calls = Cell::new(0);
        let failed = swap_in_by_rename(&failing(&[2, 3, 4, 5, 6], &calls), &temp, &lib, &previous).expect_err("held");
        assert!(failed.stranded.is_none());
        assert_eq!(std::fs::read(&lib).expect("lib"), b"old");
    }

    #[test]
    fn a_failed_restore_says_where_the_old_binary_is() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        let calls = Cell::new(0);
        let failed = swap_in_by_rename(
            &failing(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11], &calls),
            &temp,
            &lib,
            &previous,
        )
        .expect_err("held");
        assert_eq!(failed.stranded.as_deref(), Some(previous.as_path()));
        assert!(!lib.exists());
        assert_eq!(std::fs::read(&previous).expect("previous"), b"old");
    }

    #[test]
    fn a_rollback_whose_last_step_fails_still_rolls_back() {
        let dir = Dir::new();
        let (lib, previous, temp) = setup(&dir);
        swap_in(&temp, &lib, &previous).expect("swap");
        let calls = Cell::new(0);
        let left = swap_back_by_rename(&failing(&[3, 4, 5, 6, 7], &calls), &lib, &previous)
            .expect("rolled back")
            .expect("leftover");
        assert_eq!(std::fs::read(&lib).expect("lib"), b"old");
        assert_eq!(std::fs::read(&left).expect("leftover"), b"new");
        assert!(!previous.exists());
    }
}
