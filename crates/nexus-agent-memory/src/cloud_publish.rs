//! How a cloud machine's copy of the notes changes on disk: atomically and durably (#2340).
//!
//! On Unix the copy's folder (`memory-copy`) is a symbolic link to one complete version in `memory-copy.v`. A publish
//! writes the next version there, syncs every file and folder in it, and swaps the link with one rename. A removal
//! unlinks the link. Each step syncs the folder it changed. A crash leaves the old copy or the new one on disk, never
//! part of one. A copy in place (a host from before this layout) is swapped for the link in one step on Linux.
//!
//! A reader reads one version for a whole call ([`version`], `Store::pinned`). A publish records when it replaced a
//! version and keeps it for [`READERS`], so a reader that began on it still finds its files.
//!
//! A removal first marks the copy it removes as withdrawing (`memory-copy.withdrawn`, [`withdrawing`]): until the
//! removal is on disk, every reader finds that copy off (`Store::enabled`). The mark names the version it withdraws,
//! so it never covers a copy published after it. A removal first turns off every version on disk, so a reader pinned to
//! an older one finds it off too. A removal that cannot unlink the copy leaves it off in place.
//!
//! Elsewhere than Unix, the copy is rewritten in place, as before: cloud machines run Linux.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a replaced version stays for the readers that pinned it: far longer than one read.
const READERS: Duration = Duration::from_secs(60);

/// Whether the copy at `root`, or its version `pinned` that a reader holds, is being withdrawn: a removal of it began
/// and is not on disk yet. The mark covers the version it names, or with no name, a copy in place. A mark that does not
/// read covers every copy.
pub(crate) fn withdrawing(root: &Path, pinned: Option<&Path>) -> bool {
    let named = match fs::read(sibling(root, "withdrawn")) {
        Ok(named) => named,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return false,
        Err(_) => return true,
    };
    let version = match pinned {
        Some(pinned) => pinned.file_name().map(ToOwned::to_owned),
        None => linked(root),
    };
    match version {
        Some(version) => version.as_encoded_bytes() == named.as_slice(),
        None => true,
    }
}

/// The folder of the version the copy at `root` links to, if it is a link.
pub(crate) fn version(root: &Path) -> Option<PathBuf> {
    let target = fs::read_link(root).ok()?;
    Some(root.parent()?.join(target))
}

/// The name of the version the copy at `root` links to.
fn linked(root: &Path) -> Option<OsString> {
    fs::read_link(root).ok()?.file_name().map(ToOwned::to_owned)
}

/// `root`'s sibling `<name>.<suffix>`.
fn sibling(root: &Path, suffix: &str) -> PathBuf {
    let name = root.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    root.with_file_name(format!("{name}.{suffix}"))
}

fn parent(root: &Path) -> io::Result<&Path> {
    root.parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the copy's folder has no parent"))
}

/// Held while the copy changes: one publish or removal at a time (`memory-copy.lock`).
struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn hold(root: &Path) -> io::Result<Held> {
    fs::create_dir_all(parent(root)?)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(sibling(root, "lock"))?;
    file.lock()?;
    Ok(Held(file))
}

/// Makes `root` the copy that `write` writes into an empty folder. On disk once this returns Ok.
pub(crate) fn publish(root: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let _held = hold(root)?;
    let folder = parent(root)?;
    let versions = sibling(root, "v");
    fs::create_dir_all(&versions)?;
    let staging = tempfile::Builder::new().prefix("copy-").tempdir_in(&versions)?;
    write(staging.path())?;
    sync_tree(staging.path())?;
    let version = staging.keep();
    sync_folder(&versions)?;

    let name = version.file_name().expect("a version has a name").to_owned();
    // The version this publish replaces waits for its readers from now: recorded before the swap, so a host that stops
    // after the swap leaves it recorded. A swap that does not happen leaves the record on the current version, which
    // no retirement deletes.
    if let Some(old) = linked(root) {
        note_replaced(&versions, &old)?;
    }
    let link = sibling(root, "next");
    // A folder there is a copy in place that a swap took out before the host stopped.
    remove_all(&link)?;
    std::os::unix::fs::symlink(Path::new(versions.file_name().expect("named")).join(&name), &link)?;
    let swapped_out = swap(&link, root, &versions)?;
    sync_folder(folder)?;
    #[cfg(test)]
    if tests::stops_after_swap() {
        return Err(io::Error::other("the host stopped after the swap"));
    }
    // From here the new copy is on disk. A withdrawing mark names an older version, so it no longer covers the copy.
    if let Some(old) = swapped_out
        && let Err(error) = fs::remove_dir_all(&old)
    {
        eprintln!("nexus-agent-memory: the old copy in place stays on disk: {error}");
    }
    if let Err(error) = unmark(root) {
        eprintln!("nexus-agent-memory: an old withdrawing mark stays on disk: {error}");
    }
    if let Err(error) = retire(&versions, &name) {
        eprintln!("nexus-agent-memory: an old version of the copy stays on disk: {error}");
    }
    Ok(())
}

/// Puts the link `link` at `root`. A folder at `root` (a copy in place, or one a reader made while there was no copy)
/// is swapped with it in one step on Linux: it is then at `link`, to delete once the swap is on disk.
fn swap(link: &Path, root: &Path, versions: &Path) -> io::Result<Option<PathBuf>> {
    let is_folder = || fs::symlink_metadata(root).is_ok_and(|found| found.is_dir());
    for _ in 0..2 {
        if !is_folder() {
            match fs::rename(link, root) {
                Ok(()) => return Ok(None),
                // A reader made the folder in between: swap with it.
                Err(_) if is_folder() => continue,
                Err(error) => return Err(error),
            }
        }
        #[cfg(target_os = "linux")]
        match exchange(link, root) {
            Ok(()) => return Ok(Some(link.to_path_buf())),
            // A kernel or a file system that cannot exchange: the folder moves aside, as on other systems.
            Err(error) if matches!(error.raw_os_error(), Some(code) if code == ENOSYS || code == EINVAL) => {
                move_aside(root, versions)?;
            }
            Err(error) => return Err(error),
        }
        #[cfg(not(target_os = "linux"))]
        move_aside(root, versions)?;
    }
    let _ = versions;
    fs::rename(link, root).map(|()| None)
}

/// `renameat2`'s error codes that say the exchange is not there: no such call, or a file system without it.
#[cfg(target_os = "linux")]
const ENOSYS: i32 = rustix::io::Errno::NOSYS.raw_os_error();
#[cfg(target_os = "linux")]
const EINVAL: i32 = rustix::io::Errno::INVAL.raw_os_error();

/// Swaps `link` and `root` in one step (`renameat2` with `RENAME_EXCHANGE`). rustix makes the system call itself, so
/// a build on musl has it too: musl's C library has no wrapper for it.
#[cfg(target_os = "linux")]
fn exchange(link: &Path, root: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, link, CWD, root, RenameFlags::EXCHANGE).map_err(io::Error::from)
}

/// Removes the copy at `root`. On disk once this returns Ok. Until then, every reader finds the store off.
pub(crate) fn remove(root: &Path) -> io::Result<()> {
    let _held = hold(root)?;
    let folder = parent(root)?;
    let versions = sibling(root, "v");
    withdraw(root, &versions);
    let unlinked = match fs::symlink_metadata(root) {
        Ok(found) if found.is_dir() => move_aside(root, &versions),
        Ok(_) => fs::remove_file(root).and_then(|()| sync_folder(folder)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    // The copy stays if it did not unlink: it reads as off all the same, also if the mark did not go on disk.
    unlinked?;
    // A copy in place that a stopped swap took out holds old notes too.
    let next = sibling(root, "next");
    if fs::symlink_metadata(&next).is_ok() {
        remove_all(&next)?;
        sync_folder(folder)?;
    }
    prune(&versions, &[])?;
    unmark(root)
}

/// The removal's first steps, before anything goes: every version on disk reads as off, so a reader that pinned any of
/// them finds it off, and the copy is marked as withdrawing. A failed step is logged: the next one still runs.
fn withdraw(root: &Path, versions: &Path) {
    if let Err(error) = turn_off(root) {
        eprintln!("nexus-agent-memory: a withdrawn copy could not be turned off: {error}");
    }
    let kept = match fs::read_dir(versions) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            eprintln!("nexus-agent-memory: the old versions of a withdrawn copy could not be listed: {error}");
            Vec::new()
        }
    };
    for version in kept.iter().filter(|path| path.is_dir()) {
        if let Err(error) = turn_off(version) {
            eprintln!("nexus-agent-memory: an old version of a withdrawn copy could not be turned off: {error}");
        }
    }
    if let Err(error) = mark(root) {
        eprintln!("nexus-agent-memory: the copy is not marked as withdrawing: {error}");
    }
}

/// The copy at `root` reads as off: its `enabled` goes, on disk.
fn turn_off(root: &Path) -> io::Result<()> {
    if remove_any(&root.join("enabled"))? {
        sync_folder(root)?;
    }
    Ok(())
}

/// The file that records when a publish replaced the version `name`: a reader that pinned it began before then.
fn record(versions: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let mut file = name.to_owned();
    file.push(".replaced");
    versions.join(file)
}

/// Records, on disk, that a publish replaces the version `name` now.
fn note_replaced(versions: &Path, name: &std::ffi::OsStr) -> io::Result<()> {
    let file = File::create(record(versions, name))?;
    // A record left by a swap that did not happen is renewed: its time is this publish's.
    file.set_modified(SystemTime::now())?;
    file.sync_all()?;
    sync_folder(versions)
}

/// Deletes the versions in `versions` that no reader can hold any more: all but `current`, and those a publish
/// replaced within [`READERS`]. A version no publish replaced (one staged and never published) has no reader.
fn retire(versions: &Path, current: &std::ffi::OsStr) -> io::Result<()> {
    let now = SystemTime::now();
    for entry in fs::read_dir(versions)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == current || !entry.file_type()?.is_dir() {
            continue;
        }
        let record = record(versions, &name);
        let held = fs::metadata(&record)
            .and_then(|found| found.modified())
            .is_ok_and(|replaced| now.duration_since(replaced).unwrap_or_default() < READERS);
        if !held {
            remove_all(&entry.path())?;
            remove_any(&record)?;
        }
    }
    // Records of versions that are gone.
    for entry in fs::read_dir(versions)? {
        let path = entry?.path();
        if let Some(stem) = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_suffix(".replaced"))
            && !versions.join(stem).exists()
        {
            remove_any(&path)?;
        }
    }
    sync_folder(versions)
}

/// Removes whatever is at `path`, a folder with all it holds included.
fn remove_all(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// A folder at `root` goes into `versions`, to go with the other old versions.
fn move_aside(root: &Path, versions: &Path) -> io::Result<()> {
    fs::create_dir_all(versions)?;
    let aside = tempfile::Builder::new().prefix("aside-").tempdir_in(versions)?.keep();
    fs::remove_dir(&aside)?;
    fs::rename(root, &aside)?;
    sync_folder(parent(root)?)
}

/// Deletes every version in `versions` but those in `keep`.
fn prune(versions: &Path, keep: &[OsString]) -> io::Result<()> {
    let entries = match fs::read_dir(versions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        if keep.contains(&entry.file_name()) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    sync_folder(versions)
}

/// Marks the copy at `root` as withdrawing, on disk: the version it links to, or none for a copy in place.
fn mark(root: &Path) -> io::Result<()> {
    let named = linked(root).unwrap_or_default();
    let partial = sibling(root, "withdrawn.partial");
    let mut file = File::create(&partial)?;
    io::Write::write_all(&mut file, named.as_encoded_bytes())?;
    file.sync_all()?;
    fs::rename(&partial, sibling(root, "withdrawn"))?;
    sync_folder(parent(root)?)
}

fn unmark(root: &Path) -> io::Result<()> {
    if remove_any(&sibling(root, "withdrawn"))? {
        sync_folder(parent(root)?)?;
    }
    Ok(())
}

/// Removes the file at `path`. Whether there was one.
fn remove_any(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Syncs every file and folder under `folder`, and the folder itself.
fn sync_tree(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        } else {
            File::open(entry.path())?.sync_all()?;
        }
    }
    sync_folder(folder)
}

fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

#[cfg(test)]
#[path = "cloud_publish_tests.rs"]
mod tests;
