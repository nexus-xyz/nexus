use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Component, Path};

use nix::dir::Dir;
use nix::errno::Errno;
use nix::fcntl::{OFlag, openat};
use nix::sys::stat::Mode;

use super::{copy_if_newer, regular, session_name};

pub(super) struct SourceDirectory(Dir);

impl SourceDirectory {
    pub(super) fn open(path: &Path) -> io::Result<Option<Self>> {
        let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        if !path.is_absolute() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut directory = Dir::open(c"/", flags, Mode::empty())?;
        for part in path.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(name) => match Dir::openat(&directory, name, flags, Mode::empty()) {
                    Ok(child) => directory = child,
                    Err(Errno::ENOENT | Errno::ENOTDIR | Errno::ELOOP) => return Ok(None),
                    Err(error) => return Err(error.into()),
                },
                _ => return Err(ErrorKind::InvalidInput.into()),
            }
        }
        Ok(Some(Self(directory)))
    }

    pub(super) fn file(&self, name: &str) -> io::Result<Option<File>> {
        file(&self.0, name)
    }

    pub(super) fn copy_sessions(mut self, to: &Path) -> io::Result<()> {
        // Use an independent descriptor for openat while readdir holds the directory stream.
        let parent = nix::unistd::dup(&self.0)?;
        for entry in self.0.iter() {
            let entry = entry?;
            if let Ok(name) = entry.file_name().to_str()
                && session_name(name)
                && let Some(source) = file(&parent, name)?
            {
                copy_if_newer(source, &to.join(name))?;
            }
        }
        Ok(())
    }
}

fn file(directory: impl std::os::fd::AsFd, name: &str) -> io::Result<Option<File>> {
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let file = match openat(directory, name, flags, Mode::empty()) {
        Ok(fd) => File::from(fd),
        Err(Errno::ENOENT | Errno::ELOOP) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok((regular(&metadata) && metadata.nlink() == 1).then_some(file))
}
