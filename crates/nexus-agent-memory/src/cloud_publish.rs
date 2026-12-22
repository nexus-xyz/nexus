//! How a cloud machine's copy of the notes changes on disk: atomically and durably (#2340).
//!
//! On Unix the copy's folder (`memory-copy`) is a symbolic link to one complete version in `memory-copy.v`. A publish
//! writes the next version there, syncs every file and folder in it, and swaps the link with one rename. A removal
//! unlinks the link. Each step syncs the folder it changed. A reader sees the old copy or the new one, never part of
//! one, and a crash leaves one of them on disk. A copy in place (a host from before this layout) is moved aside first.
//!
//! A removal marks the copy as withdrawing first (`memory-copy.withdrawn`, [`withdrawing`]): until the removal is on
//! disk, every reader finds the store off ([`crate::Store::enabled`]). The mark goes only once a removal or a later
//! publish is on disk.
//!
//! Elsewhere the copy is rewritten in place, as before: cloud machines run Linux. This module is Unix-only.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// Whether the copy at `root` is being withdrawn: a removal began and is not on disk yet.
pub(crate) fn withdrawing(root: &Path) -> bool {
    sibling(root, "withdrawn").exists()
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

/// Makes `root` the copy that `write` writes into an empty folder. On disk, with the withdrawing mark gone, once this
/// returns Ok.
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

    let name = version.file_name().expect("a version has a name");
    let link = sibling(root, "next");
    remove_file(&link)?;
    std::os::unix::fs::symlink(Path::new(versions.file_name().expect("named")).join(name), &link)?;
    move_aside(root, &versions)?;
    fs::rename(&link, root)?;
    sync_folder(folder)?;
    unmark(root)?;
    // The new copy is on disk: an old version that stays only takes space, until the next publish or removal.
    if let Err(error) = prune(&versions, Some(name)) {
        eprintln!("nexus-agent-memory: an old version of the copy stays on disk: {error}");
    }
    Ok(())
}

/// Removes the copy at `root`. On disk once this returns Ok. Until then, every reader finds the store off.
pub(crate) fn remove(root: &Path) -> io::Result<()> {
    let _held = hold(root)?;
    let folder = parent(root)?;
    let versions = sibling(root, "v");
    if let Err(error) = mark(root) {
        eprintln!("nexus-agent-memory: the copy is not marked as withdrawing: {error}");
    }
    match fs::symlink_metadata(root) {
        Ok(found) if found.is_dir() => move_aside(root, &versions)?,
        Ok(_) => fs::remove_file(root)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    sync_folder(folder)?;
    prune(&versions, None)?;
    unmark(root)
}

/// A copy written in place at `root` goes into `versions`, to go with the other old versions.
fn move_aside(root: &Path, versions: &Path) -> io::Result<()> {
    match fs::symlink_metadata(root) {
        Ok(found) if found.is_dir() => {
            fs::create_dir_all(versions)?;
            let aside = tempfile::Builder::new().prefix("aside-").tempdir_in(versions)?.keep();
            fs::remove_dir(&aside)?;
            fs::rename(root, &aside)?;
            sync_folder(parent(root)?)
        }
        _ => Ok(()),
    }
}

/// Deletes every version in `versions` but `keep`.
fn prune(versions: &Path, keep: Option<&std::ffi::OsStr>) -> io::Result<()> {
    let entries = match fs::read_dir(versions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        if Some(entry.file_name().as_os_str()) == keep {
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

fn mark(root: &Path) -> io::Result<()> {
    let marked = sibling(root, "withdrawn");
    File::create(&marked)?.sync_all()?;
    sync_folder(parent(root)?)
}

fn unmark(root: &Path) -> io::Result<()> {
    if remove_file(&sibling(root, "withdrawn"))? {
        sync_folder(parent(root)?)?;
    }
    Ok(())
}

/// Whether there was a file to remove.
fn remove_file(path: &Path) -> io::Result<bool> {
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
