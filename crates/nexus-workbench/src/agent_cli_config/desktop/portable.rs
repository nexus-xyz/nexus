use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::{copy_if_newer, open_regular, session_name};

pub(super) struct SourceDirectory {
    path: PathBuf,
    #[cfg(windows)]
    _parents: Vec<File>,
}

impl SourceDirectory {
    pub(super) fn open(path: &Path) -> io::Result<Option<Self>> {
        if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
            return Err(ErrorKind::InvalidInput.into());
        }
        #[cfg(windows)]
        let parents = match pin_directories(path) {
            Ok(parents) => parents,
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => return Ok(None),
            Err(error) => return Err(error),
        };
        #[cfg(not(windows))]
        if !path.is_dir() {
            return Ok(None);
        }
        Ok(Some(Self {
            path: path.to_path_buf(),
            #[cfg(windows)]
            _parents: parents,
        }))
    }

    pub(super) fn file(&self, name: &str) -> io::Result<Option<File>> {
        match open_regular(&self.path.join(name), OpenOptions::new().read(true)) {
            Ok(file) => Ok(Some(file)),
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn copy_sessions(self, to: &Path) -> io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if let Some(name) = entry.file_name().to_str()
                && session_name(name)
                && entry.file_type()?.is_file()
                && let Some(source) = self.file(name)?
            {
                copy_if_newer(source, &to.join(name))?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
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
            return Err(ErrorKind::InvalidData.into());
        }
        parents.push(handle);
    }
    Ok(parents)
}
