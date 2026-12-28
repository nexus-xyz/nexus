//! Copies what a run made into a folder on another file system. That can be one that a process serves (FUSE), where each
//! call takes a while: a file takes few calls, and many files go at once.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Error, Result};
use std::os::fd::{AsFd, IntoRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, SeekFrom, Stat, Timespec, Timestamps, XattrFlags};
use rustix::io::Errno;

use super::{Root, kind, names_in, permissions, stat_in};
use crate::clone::some_at_once;

/// Most files that are copied at once.
const AT_ONCE: usize = 8;

/// The files of one folder that one worker copies before it takes others.
const TOGETHER: usize = 32;

/// One thing to copy. `part`: the number of the part it is in; none for a folder that only leads to one.
struct Entry {
    part: Option<usize>,
    path: PathBuf,
    stat: Stat,
}

/// Why each part that could not be copied stays out: the first error.
#[derive(Default)]
struct Failed(Mutex<HashMap<Option<usize>, Error>>);

impl Failed {
    /// Does `work` for `part`, unless the part failed already.
    fn unless(&self, part: Option<usize>, work: impl FnOnce() -> Result<()>) {
        let failed = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !failed().contains_key(&part)
            && let Err(error) = work()
        {
            failed().entry(part).or_insert(error);
        }
    }
}

impl Root {
    /// Copies `parts` of `from` to the same places in this folder, which has none of them. Their rights, times, links and
    /// second names stay as they are. Answers the parts that could not be copied, and why; nothing of those stays.
    pub(in crate::clone::setup_copy) fn bring(&self, from: &Root, parts: &[&Path]) -> Result<HashMap<PathBuf, String>> {
        let failed = Failed::default();
        let (mut folders, mut files) = (ways_to(from, parts)?, Vec::new());
        let all: HashSet<&Path> = parts.iter().copied().collect();
        for (at, part) in parts.iter().enumerate() {
            // One inside another goes with it.
            if !part.ancestors().skip(1).any(|above| all.contains(above)) {
                failed.unless(Some(at), || walk(from, at, part, &mut folders, &mut files));
            }
        }

        // A folder comes after the one that holds it.
        let depth = |folder: &Entry| folder.path.components().count();
        folders.sort_by_key(depth);
        for level in folders.chunk_by(|a, b| depth(a) == depth(b)) {
            some_at_once(AT_ONCE, level, |folder| {
                failed.unless(folder.part, || {
                    let (holds, name) = self.place(&folder.path)?;
                    Ok(rustix::fs::mkdirat(&holds, name, Mode::RWXU)?)
                });
            });
        }

        let (files, second) = by_first_name(files);
        let groups: Vec<&[Entry]> = files
            .chunk_by(|a, b| a.path.parent() == b.path.parent())
            .flat_map(|folder| folder.chunks(TOGETHER))
            .collect();
        let hidden = hidden_rights();
        some_at_once(AT_ONCE, &groups, |group| {
            let holds = group[0].path.parent().unwrap_or(Path::new(""));
            let open = || Ok::<_, Error>((from.folder(holds)?, self.folder(holds)?));
            let open = open();
            for file in *group {
                failed.unless(file.part, || match &open {
                    Ok((source, target)) => copy(source, target, file, hidden),
                    Err(error) => Err(Error::new(error.kind(), error.to_string())),
                });
            }
        });
        for (entry, first) in &second {
            failed.unless(entry.part, || {
                let ((holds, name), (first, known)) = (self.place(&entry.path)?, self.place(first)?);
                Ok(rustix::fs::linkat(&first, known, &holds, name, AtFlags::empty())?)
            });
        }

        // Last: what comes in a folder changes its time, and it may be one that nobody may write in.
        folders.reverse();
        for level in folders.chunk_by(|a, b| depth(a) == depth(b)) {
            some_at_once(AT_ONCE, level, |folder| {
                failed.unless(folder.part, || finish(from, self, folder));
            });
        }

        let mut failed = failed.0.into_inner().unwrap_or_else(PoisonError::into_inner);
        if let Some(error) = failed.remove(&None) {
            return Err(error);
        }
        let mut left = HashMap::new();
        for (part, error) in failed {
            let part = parts[part.unwrap_or_default()];
            self.discard(part)?;
            left.insert(part.to_path_buf(), format!("it could not be copied: {error}"));
        }
        Ok(left)
    }
}

/// The folders that lead to `parts` and are not in one.
fn ways_to(from: &Root, parts: &[&Path]) -> Result<Vec<Entry>> {
    let all: HashSet<&Path> = parts.iter().copied().collect();
    let ways: BTreeSet<&Path> = parts
        .iter()
        .flat_map(|part| part.ancestors().skip(1))
        .filter(|way| !way.as_os_str().is_empty() && !way.ancestors().any(|above| all.contains(above)))
        .collect();
    ways.into_iter()
        .map(|way| {
            Ok(Entry {
                part: None,
                path: way.to_path_buf(),
                stat: from.stat(way).ok_or(Error::from(Errno::NOENT))?,
            })
        })
        .collect()
}

/// Lists `part` of `from`, and all in it.
fn walk(from: &Root, at: usize, part: &Path, folders: &mut Vec<Entry>, files: &mut Vec<Entry>) -> Result<()> {
    let entry = |path: PathBuf, stat| Entry {
        part: Some(at),
        path,
        stat,
    };
    let stat = from.stat(part).ok_or(Error::from(Errno::NOENT))?;
    if kind(&stat) != FileType::Directory {
        files.push(entry(part.to_path_buf(), stat));
        return Ok(());
    }
    let mut open = vec![part.to_path_buf()];
    folders.push(entry(part.to_path_buf(), stat));
    while let Some(path) = open.pop() {
        let folder = from.folder(&path)?;
        for name in names_in(&folder)? {
            let stat = stat_in(&folder, &name)?.ok_or(Error::from(Errno::NOENT))?;
            let inside = path.join(&name);
            if kind(&stat) == FileType::Directory {
                open.push(inside.clone());
                folders.push(entry(inside, stat));
            } else {
                files.push(entry(inside, stat));
            }
        }
    }
    Ok(())
}

/// The files that are copied, and each second name of one with its first. A name in another part is a file of its own:
/// one part can stay out without the other.
fn by_first_name(files: Vec<Entry>) -> (Vec<Entry>, Vec<(Entry, PathBuf)>) {
    let mut known: BTreeMap<(Option<usize>, u64), PathBuf> = BTreeMap::new();
    let (mut first, mut second) = (Vec::with_capacity(files.len()), Vec::new());
    for file in files {
        if file.stat.st_nlink > 1 {
            // What a run made is all on one disk.
            match known.entry((file.part, file.stat.st_ino)) {
                std::collections::btree_map::Entry::Occupied(name) => {
                    second.push((file, name.get().clone()));
                    continue;
                }
                std::collections::btree_map::Entry::Vacant(place) => {
                    place.insert(file.path.clone());
                }
            }
        }
        first.push(file);
    }
    (first, second)
}

/// The rights that a new file of this process does not get (its `umask`). All of them when that is not known.
fn hidden_rights() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix("Umask:"))
        .and_then(|rights| u32::from_str_radix(rights.trim(), 8).ok())
        .unwrap_or(0o777)
}

fn times(stat: &Stat) -> Timestamps {
    Timestamps {
        last_access: Timespec {
            tv_sec: stat.st_atime,
            tv_nsec: stat.st_atime_nsec as _,
        },
        last_modification: Timespec {
            tv_sec: stat.st_mtime,
            tv_nsec: stat.st_mtime_nsec as _,
        },
    }
}

/// Copies one file or link from the folder `source` to the folder `target`.
fn copy(source: &OwnedFd, target: &OwnedFd, entry: &Entry, hidden: u32) -> Result<()> {
    let name = entry.path.file_name().ok_or(Error::from(Errno::INVAL))?;
    if kind(&entry.stat) == FileType::Symlink {
        let to = rustix::fs::readlinkat(source, name, Vec::new())?;
        rustix::fs::symlinkat(&to, target, name)?;
        rustix::fs::utimensat(target, name, &times(&entry.stat), AtFlags::SYMLINK_NOFOLLOW)?;
        return Ok(());
    }
    if kind(&entry.stat) != FileType::RegularFile {
        return Err(Error::other("it is no file, folder or link"));
    }
    let common = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let from = File::from(rustix::fs::openat(
        source,
        name,
        OFlags::RDONLY | common,
        Mode::empty(),
    )?);
    let rights = permissions(&entry.stat);
    let new = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | common;
    let to = File::from(rustix::fs::openat(target, name, new, Mode::from_raw_mode(rights))?);
    let stat = rustix::fs::fstat(&from)?;
    if (stat.st_blocks as u64) * 512 < stat.st_size as u64 {
        copy_with_holes(&from, &to, stat.st_size as u64)?;
    } else {
        std::io::copy(&mut &from, &mut &to)?;
    }
    attributes(&from, &to);
    if rights & hidden != 0 {
        rustix::fs::fchmod(&to, Mode::from_raw_mode(rights))?;
    }
    rustix::fs::futimens(&to, &times(&entry.stat))?;
    // A file system can tell only here that a write failed.
    Ok(nix::unistd::close(to.into_raw_fd())?)
}

/// Copies only the places of a file that hold something, so that it takes no more of the disk than before.
fn copy_with_holes(mut from: &File, mut to: &File, size: u64) -> Result<()> {
    use std::io::{Read, Seek};
    rustix::fs::ftruncate(to, size)?;
    let mut at = 0;
    while at < size {
        let start = match rustix::fs::seek(from, SeekFrom::Data(at)) {
            Ok(start) => start,
            // Nothing more in it.
            Err(Errno::NXIO) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        at = rustix::fs::seek(from, SeekFrom::Hole(start))?;
        from.seek(std::io::SeekFrom::Start(start))?;
        to.seek(std::io::SeekFrom::Start(start))?;
        std::io::copy(&mut from.take(at - start), &mut to)?;
    }
    Ok(())
}

/// The marks a program put on its own file. One that the other file system does not take is left out, as `cp -a` does.
fn attributes(from: impl AsFd, to: impl AsFd) {
    let mut names = vec![0; 4096];
    let Ok(size) = rustix::fs::flistxattr(&from, &mut names[..]) else {
        return;
    };
    for name in names[..size].split(|byte| *byte == 0) {
        if !name.starts_with(b"user.") {
            continue;
        }
        let mut value = vec![0; 65536];
        if let Ok(size) = rustix::fs::fgetxattr(&from, name, &mut value[..]) {
            let _ = rustix::fs::fsetxattr(&to, name, &value[..size], XattrFlags::empty());
        }
    }
}

/// Gives a folder the rights and times of the one it was copied from.
fn finish(from: &Root, to: &Root, folder: &Entry) -> Result<()> {
    let (source, target) = (from.folder(&folder.path)?, to.folder(&folder.path)?);
    attributes(&source, &target);
    let rights = permissions(&folder.stat);
    if rights != 0o700 {
        rustix::fs::fchmod(&target, Mode::from_raw_mode(rights))?;
    }
    Ok(rustix::fs::futimens(&target, &times(&folder.stat))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that a copy must keep, as `find` tells it, with each file's content.
    fn told(folder: &Path) -> String {
        let out = crate::process::command("sh")
            .args(["-c", "cd \"$1\" && find . -mindepth 1 -printf '%P %y %m %n %s %T@ %l\\n' | sort; find . -type f -exec sha256sum {} + | sort", "sh"])
            .arg(folder)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn a_copy_is_the_same_and_one_part_that_fails_leaves_nothing() {
        let top = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let made = crate::process::command("sh")
            .args([
                "-c",
                "set -e; cd \"$1\"; mkdir -p from/way/deps/a/b from/way/deps/empty from/bad to; cd from\n\
                 for n in $(seq 100); do echo $n > way/deps/a/$n; done\n\
                 echo run > way/deps/a/b/tool; chmod 755 way/deps/a/b/tool; ln way/deps/a/b/tool way/deps/again\n\
                 ln -s ../nowhere way/deps/link; truncate -s 5M way/deps/holes; printf x | dd of=way/deps/holes bs=1 seek=3000000 conv=notrunc 2>/dev/null\n\
                 echo all > way/deps/open; chmod 666 way/deps/open; echo one > alone; echo ok > bad/ok; mkfifo bad/pipe\n\
                 find . -exec touch -h -d '2020-02-03 04:05:06.789' {} +\n\
                 chmod 555 way/deps/a/b; chmod 750 way",
                "sh",
            ])
            .arg(top.path())
            .status();
        assert!(made.is_ok_and(|status| status.success()));
        let (from, to) = (top.path().join("from"), top.path().join("to"));
        let open = |path: &Path| Root::open(path).unwrap_or_else(|e| panic!("{e}"));
        let parts = ["way/deps", "way/deps/a", "alone", "bad"].map(Path::new);
        let left = open(&to).bring(&open(&from), &parts).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(left.keys().collect::<Vec<_>>(), [Path::new("bad")], "{left:?}");
        assert!(!to.join("bad").exists());
        std::fs::remove_dir_all(from.join("bad")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(told(&to), told(&from));
        use std::os::unix::fs::MetadataExt;
        let holes = std::fs::metadata(to.join("way/deps/holes")).unwrap_or_else(|e| panic!("{e}"));
        assert!(holes.blocks() * 512 < 1 << 20, "{}", holes.blocks());
    }
}
