use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::{check_session_file, copy_legacy, open_regular, session_name};

pub(super) struct SourceDirectory {
    path: PathBuf,
    _parents: Vec<File>,
}

impl SourceDirectory {
    pub(super) fn open(path: &Path) -> io::Result<Option<Self>> {
        if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let parents = match pin_directories(path) {
            Ok(parents) => parents,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        Ok(Some(Self {
            path: path.to_path_buf(),
            _parents: parents,
        }))
    }

    pub(super) fn file(&self, name: &str) -> io::Result<Option<File>> {
        match open_regular(&self.path.join(name), OpenOptions::new().read(true)) {
            Ok(file) => check_session_file(&file).map(|()| Some(file)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn copy_sessions(self, to: &Path) -> io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if let Some(name) = entry.file_name().to_str()
                && session_name(name)
            {
                copy_legacy(self.file(name), name, to)?;
            }
        }
        Ok(())
    }
}

pub(super) fn pin_directories(path: &Path) -> io::Result<Vec<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let ancestors: Vec<_> = path.ancestors().filter(|part| part.is_absolute()).collect();
    let mut parents = Vec::with_capacity(ancestors.len());
    for parent in ancestors.into_iter().rev() {
        let handle = OpenOptions::new()
            .access_mode(1) // FILE_LIST_DIRECTORY
            .share_mode(3) // FILE_SHARE_READ | FILE_SHARE_WRITE
            .custom_flags(0x0220_0000) // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
            .open(parent)?;
        if !super::directory(&handle.metadata()?) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Nexus cannot protect {}. Set your home folder to a path without junctions or links.",
                    parent.display()
                ),
            ));
        }
        parents.push(handle);
    }
    Ok(parents)
}
