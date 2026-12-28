//! Files below one folder, never through a link: every path is opened below the folder with `openat2`, which refuses a
//! link on the way, and the last name is used from that open folder. So a path always means the entry it names, and
//! a move never replaces anything.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{Error, Read, Result};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags, Stat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

mod bring;

/// How one path went.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Moved {
    Done,
    /// The target has something there already.
    Taken,
    /// A folder on the way is a link or a mount, or the path is not a plain one.
    Refused,
}

/// What [`Root::tidy`] saw.
#[derive(Debug, Default)]
pub(super) struct Tidied {
    /// The folders that hold nothing.
    pub(super) empty: Vec<PathBuf>,
    /// The folders that could not be tidied. Nothing in them, and nothing that holds them, may be moved.
    pub(super) failed: HashSet<PathBuf>,
}

/// An open folder. The paths its methods take are relative to it.
#[derive(Debug)]
pub(super) struct Root(OwnedFd);

pub(super) fn is_git(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

fn kind(stat: &Stat) -> FileType {
    FileType::from_raw_mode(stat.st_mode)
}

/// The file mode's nine permission bits: a set-user-id bit never goes along.
fn permissions(stat: &Stat) -> u32 {
    stat.st_mode & 0o777
}

fn open_below(folder: &OwnedFd, path: &Path, flags: OFlags) -> rustix::io::Result<OwnedFd> {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    let resolve =
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV;
    rustix::io::retry_on_intr(|| rustix::fs::openat2(folder, path, flags | OFlags::CLOEXEC, Mode::empty(), resolve))
}

/// None: there is nothing.
fn stat_in(folder: &OwnedFd, name: &OsStr) -> Result<Option<Stat>> {
    match rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(stat)),
        Err(Errno::NOENT) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Lets the owner list and change `folder`, and answers the permissions it had. A package cache has folders nobody may
/// write in, and moving one changes it.
fn open_up(folder: &OwnedFd) -> Result<u32> {
    let had = permissions(&rustix::fs::fstat(folder)?);
    if had & 0o700 != 0o700 {
        set_permissions(folder, had | 0o700)?;
    }
    Ok(had)
}

/// By the open folder and never by its path; `fchmod` refuses one that is open for its path only.
fn set_permissions(folder: &OwnedFd, permissions: u32) -> Result<()> {
    let itself = format!("/proc/self/fd/{}", folder.as_raw_fd());
    Ok(rustix::fs::chmod(itself, Mode::from_raw_mode(permissions))?)
}

/// Drops the access lists of `name` in `folder`: they would keep a former owner's access.
fn drop_access_lists(folder: &OwnedFd, name: &OsStr) -> Result<()> {
    let path = Path::new("/proc/self/fd")
        .join(folder.as_raw_fd().to_string())
        .join(name);
    for list in ["system.posix_acl_access", "system.posix_acl_default"] {
        match rustix::fs::lremovexattr(&path, list) {
            Ok(()) | Err(Errno::NODATA | Errno::OPNOTSUPP) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Moves `name` from `source` to `target`, and answers false when something is there.
fn moved_unless_taken(source: &OwnedFd, target: &OwnedFd, name: &OsStr, kind: FileType) -> Result<bool> {
    match rustix::fs::renameat_with(source, name, target, name, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(true),
        Err(Errno::EXIST) => Ok(false),
        // A file system may not know this kind of move. A cloud machine's first one (FUSE) may be such.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => moved_in_steps(source, target, name, kind),
        Err(error) => Err(error.into()),
    }
}

/// [`moved_unless_taken`] with what every file system has. A folder can only take the place of an empty folder, and a
/// second name for a file or a link is never made over another one.
fn moved_in_steps(source: &OwnedFd, target: &OwnedFd, name: &OsStr, kind: FileType) -> Result<bool> {
    let done = if kind == FileType::Directory {
        rustix::fs::renameat(source, name, target, name)
    } else {
        rustix::fs::linkat(source, name, target, name, AtFlags::empty())
            .and_then(|()| rustix::fs::unlinkat(source, name, AtFlags::empty()))
    };
    match done {
        Ok(()) => Ok(true),
        Err(Errno::EXIST | Errno::NOTEMPTY | Errno::NOTDIR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The names in `folder`, without `.` and `..`.
fn names_in(folder: &OwnedFd) -> Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in Dir::read_from(folder)? {
        let name = OsString::from_vec(entry?.file_name().to_bytes().to_vec());
        if name != "." && name != ".." {
            names.push(name);
        }
    }
    Ok(names)
}

/// The folder and the name of a plain path: no `..`, nothing named `.git`.
fn plain(relative: &Path) -> Option<(&Path, &OsStr)> {
    let plain = relative
        .components()
        .all(|part| matches!(part, Component::Normal(name) if !is_git(name)));
    plain.then(|| relative.parent().zip(relative.file_name())).flatten()
}

impl Root {
    /// Also an error where the kernel has no `openat2` (before 5.6).
    pub(super) fn open(path: &Path) -> Result<Root> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let root = Root(rustix::fs::open(path, flags, Mode::empty())?);
        root.folder(Path::new(""))?;
        Ok(root)
    }

    /// The number of the file system that shows this folder.
    pub(super) fn disk(&self) -> Result<u64> {
        Ok(rustix::fs::fstat(&self.0)?.st_dev)
    }

    /// Removes `relative` and all in it.
    fn discard(&self, relative: &Path) -> Result<()> {
        let (folder, name) = match self.place(relative) {
            Ok(place) => place,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        match stat_in(&folder, name)? {
            None => Ok(()),
            Some(stat) if kind(&stat) == FileType::Directory => {
                let path = Path::new("/proc/self/fd").join(folder.as_raw_fd().to_string());
                std::fs::remove_dir_all(path.join(name))
            }
            Some(_) => Ok(rustix::fs::unlinkat(&folder, name, AtFlags::empty())?),
        }
    }

    fn folder(&self, relative: &Path) -> rustix::io::Result<OwnedFd> {
        open_below(&self.0, relative, OFlags::RDONLY | OFlags::DIRECTORY)
    }

    /// The folder of `relative` and its name in there.
    fn place<'a>(&self, relative: &'a Path) -> Result<(OwnedFd, &'a OsStr)> {
        let name = relative.file_name().ok_or(Error::from(Errno::INVAL))?;
        Ok((self.folder(relative.parent().unwrap_or(Path::new("")))?, name))
    }

    /// None: there is nothing, or no way there without a link.
    pub(super) fn stat(&self, relative: &Path) -> Option<Stat> {
        let (folder, name) = self.place(relative).ok()?;
        stat_in(&folder, name).ok()?
    }

    /// `relative` when it is a plain file. Opened so that a pipe never holds the caller.
    fn file(&self, relative: &Path) -> Option<std::fs::File> {
        let file = open_below(&self.0, relative, OFlags::RDONLY | OFlags::NONBLOCK).ok()?;
        let stat = rustix::fs::fstat(&file).ok()?;
        (kind(&stat) == FileType::RegularFile).then(|| file.into())
    }

    /// The content of a plain file of at most `most` bytes. None for anything else.
    pub(super) fn read(&self, relative: &Path, most: u64) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        self.file(relative)?.take(most + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 <= most).then_some(bytes)
    }

    /// The SHA-256 of a plain file's first `most` bytes.
    pub(super) fn digest(&self, relative: &Path, most: u64) -> Option<Vec<u8>> {
        let mut hash = Sha256::new();
        std::io::copy(&mut self.file(relative)?.take(most), &mut HashWriter(&mut hash)).ok()?;
        Some(hash.finalize().to_vec())
    }

    /// Where the link `relative` leads.
    pub(super) fn link(&self, relative: &Path) -> Option<Vec<u8>> {
        let (folder, name) = self.place(relative).ok()?;
        let link = rustix::fs::readlinkat(&folder, name, Vec::new()).ok()?;
        Some(link.into_bytes())
    }

    /// The names in the folder `relative`; none when it is no folder.
    pub(super) fn names(&self, relative: &Path) -> Vec<OsString> {
        self.folder(relative)
            .map_err(Error::from)
            .and_then(|folder| names_in(&folder))
            .unwrap_or_default()
    }

    /// All that is below, but for this folder's `.git`; each with whether it is a folder that holds something.
    pub(super) fn all(&self) -> Result<HashMap<PathBuf, bool>> {
        let mut found = HashMap::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(at) = folders.pop() {
            let folder = self.folder(&at)?;
            let mut held = false;
            for name in names_in(&folder)? {
                if at.as_os_str().is_empty() && name == ".git" {
                    continue;
                }
                held = true;
                let inside = at.join(&name);
                if stat_in(&folder, &name)?.is_some_and(|stat| kind(&stat) == FileType::Directory) {
                    folders.push(inside.clone());
                }
                found.insert(inside, false);
            }
            if held && let Some(filled) = found.get_mut(&at) {
                *filled = true;
            }
        }
        Ok(found)
    }

    /// Whether `relative` is missing, or a folder that holds nothing.
    pub(super) fn is_empty_or_missing(&self, relative: &Path) -> bool {
        match self.stat(relative) {
            Some(stat) => kind(&stat) == FileType::Directory && self.names(relative).is_empty(),
            None => true,
        }
    }

    /// Makes everything below this folder safe to read and to move: only files, folders and links stay, nothing is
    /// named `.git` (git would run what its config names) but this folder's own, no access list is left, and the owner
    /// may enter each folder. One folder that fails does not stop the others. Only in the folders that `within` has too,
    /// when it is given.
    pub(super) fn tidy(&self, within: Option<&Root>) -> Tidied {
        let mut tidied = Tidied::default();
        let mut folders = vec![PathBuf::new()];
        while let Some(at) = folders.pop() {
            // One that cannot be opened is there all the same.
            let missing = |within: &Root| matches!(within.folder(&at), Err(Errno::NOENT | Errno::NOTDIR));
            if within.is_some_and(missing) {
                continue;
            }
            match self.tidy_folder(&at, &mut folders) {
                Ok(left) if left == 0 && !at.as_os_str().is_empty() => tidied.empty.push(at),
                Ok(_) => {}
                Err(error) => {
                    eprintln!("nexus-workbench: setup: could not tidy {}: {error}", at.display());
                    tidied.failed.insert(at);
                }
            }
        }
        tidied
    }

    /// Answers how many entries stay in the folder `at`, and adds those that are folders to `folders`.
    fn tidy_folder(&self, at: &Path, folders: &mut Vec<PathBuf>) -> Result<usize> {
        // Nobody may enter it yet, so it opens for its path only.
        let closed = open_below(&self.0, at, OFlags::PATH | OFlags::DIRECTORY)?;
        if permissions(&rustix::fs::fstat(&closed)?) & 0o500 != 0o500 {
            open_up(&closed)?;
        }
        let folder = open_below(&closed, Path::new(""), OFlags::RDONLY | OFlags::DIRECTORY)?;
        let mut left = 0;
        for name in names_in(&folder)? {
            if at.as_os_str().is_empty() && name == ".git" {
                continue;
            }
            let Some(stat) = stat_in(&folder, &name)? else { continue };
            let kind = kind(&stat);
            let stays = matches!(kind, FileType::RegularFile | FileType::Directory | FileType::Symlink);
            if is_git(&name) || !stays {
                open_up(&folder)?;
                if kind == FileType::Directory {
                    // By the open folder; it follows no link below.
                    let path = Path::new("/proc/self/fd").join(folder.as_raw_fd().to_string());
                    std::fs::remove_dir_all(path.join(&name))?;
                } else {
                    rustix::fs::unlinkat(&folder, &name, AtFlags::empty())?;
                }
                continue;
            }
            left += 1;
            if kind != FileType::Symlink {
                drop_access_lists(&folder, &name)?;
            }
            if kind == FileType::Directory {
                folders.push(at.join(&name));
            }
        }
        Ok(left)
    }

    /// Makes the folder `relative` here, and those above it, with the permissions they have in `like`.
    pub(super) fn make_folders(&self, like: &Root, relative: &Path) -> Result<Moved> {
        Ok(match self.made_folders(like, relative)? {
            Ok(_) => Moved::Done,
            Err(moved) => moved,
        })
    }

    fn made_folders(&self, like: &Root, relative: &Path) -> Result<std::result::Result<OwnedFd, Moved>> {
        let mut folder = self.folder(Path::new(""))?;
        let mut at = PathBuf::new();
        for part in relative.components() {
            let Component::Normal(name) = part else {
                return Ok(Err(Moved::Refused));
            };
            at.push(name);
            let open = |folder: &OwnedFd| open_below(folder, Path::new(name), OFlags::RDONLY | OFlags::DIRECTORY);
            let mut next = open(&folder);
            if matches!(next, Err(Errno::NOENT)) {
                let made = rustix::fs::mkdirat(&folder, name, Mode::RWXU);
                next = open(&folder);
                match made {
                    // More goes in it: the owner may write.
                    Ok(()) => {
                        let mode = like.stat(&at).map_or(0o755, |stat| permissions(&stat));
                        set_permissions(next.as_ref().map_err(|error| Error::from(*error))?, mode | 0o700)?;
                    }
                    // Somebody else made it meanwhile.
                    Err(Errno::EXIST) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            folder = match next {
                Ok(next) => next,
                Err(Errno::LOOP | Errno::XDEV) => return Ok(Err(Moved::Refused)),
                Err(Errno::NOTDIR) => return Ok(Err(Moved::Taken)),
                Err(error) => return Err(error.into()),
            };
        }
        Ok(Ok(folder))
    }

    /// Moves `relative` from `from` to the same place here, unless something is there. An empty folder counts as
    /// nothing when a folder comes.
    pub(super) fn take(&self, from: &Root, relative: &Path) -> Result<Moved> {
        let Some((parent, name)) = plain(relative) else {
            return Ok(Moved::Refused);
        };
        let source = match from.folder(parent) {
            Ok(source) => source,
            Err(Errno::LOOP | Errno::XDEV) => return Ok(Moved::Refused),
            Err(Errno::NOENT) => return Ok(Moved::Done),
            Err(error) => return Err(error.into()),
        };
        let Some(stat) = stat_in(&source, name)? else {
            return Ok(Moved::Done);
        };
        let target = match self.made_folders(from, parent)? {
            Ok(target) => target,
            Err(moved) => return Ok(moved),
        };
        open_up(&source)?;
        let mut folder = None;
        if kind(&stat) == FileType::Directory {
            match rustix::fs::unlinkat(&target, name, AtFlags::REMOVEDIR) {
                Ok(()) | Err(Errno::NOENT) => {}
                Err(Errno::NOTEMPTY | Errno::EXIST | Errno::NOTDIR) => return Ok(Moved::Taken),
                Err(error) => return Err(error.into()),
            }
            let open = open_below(&source, Path::new(name), OFlags::PATH | OFlags::DIRECTORY)?;
            // Its own entry for the folder above it changes too.
            let had = open_up(&open)?;
            folder = Some((open, had));
        }
        if !moved_unless_taken(&source, &target, name, kind(&stat))? {
            return Ok(Moved::Taken);
        }
        if let Some((folder, had)) = folder {
            set_permissions(&folder, had)?;
        }
        Ok(Moved::Done)
    }
}

struct HashWriter<'a>(&'a mut Sha256);

impl std::io::Write for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The move for a file system without the one that never replaces: it does not replace either.
    #[test]
    fn a_move_in_steps_never_replaces_what_is_there() {
        let root = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let (from, to) = (root.path().join("from"), root.path().join("to"));
        for folder in [&from, &to] {
            std::fs::create_dir(folder).unwrap_or_else(|e| panic!("{e}"));
        }
        let write = |path: PathBuf, text: &str| std::fs::write(path, text).unwrap_or_else(|e| panic!("{e}"));
        let folder = |path: PathBuf| std::fs::create_dir(path).unwrap_or_else(|e| panic!("{e}"));
        let link = |to: &str, path: PathBuf| std::os::unix::fs::symlink(to, path).unwrap_or_else(|e| panic!("{e}"));
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap_or_default();
        let (source, target) = [&from, &to]
            .map(|path| Root::open(path).unwrap_or_else(|e| panic!("{e}")).0)
            .into();
        let step = |name: &str, kind| {
            moved_in_steps(&source, &target, OsStr::new(name), kind).unwrap_or_else(|e| panic!("{name}: {e}"))
        };

        write(from.join("file"), "new");
        link("nowhere", from.join("link"));
        folder(from.join("full"));
        write(from.join("full/inside"), "new");
        assert!(step("file", FileType::RegularFile) && step("link", FileType::Symlink));
        assert!(step("full", FileType::Directory));
        assert_eq!(read(to.join("file")), "new");
        assert_eq!(read(to.join("full/inside")), "new");
        assert!(to.join("link").is_symlink());
        assert_eq!(std::fs::read_dir(&from).map(Iterator::count).unwrap_or(9), 0);

        // Something is at each place now.
        write(from.join("file"), "newer");
        write(from.join("link"), "newer");
        folder(from.join("full"));
        write(from.join("full/other"), "newer");
        assert!(!step("file", FileType::RegularFile) && !step("link", FileType::RegularFile));
        assert!(!step("full", FileType::Directory));
        folder(from.join("late"));
        write(to.join("late"), "a file");
        assert!(!step("late", FileType::Directory));
        assert_eq!(read(to.join("file")), "new");
        assert!(to.join("link").is_symlink() && !to.join("full/other").exists());
        assert_eq!(read(to.join("late")), "a file");
        assert_eq!(read(from.join("full/other")), "newer");
    }
}
