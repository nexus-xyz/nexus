use std::io;
use std::path::Path;

pub(super) struct ProbeDir(tempfile::TempDir);

impl ProbeDir {
    pub(super) fn new() -> io::Result<Self> {
        tempfile::tempdir().map(Self)
    }

    pub(super) fn path(&self) -> &Path {
        self.0.path()
    }
}

#[cfg(unix)]
impl Drop for ProbeDir {
    fn drop(&mut self) {
        // Vibe's temporary package cache contains read-only directories.
        if let Err(error) = writable::open(self.path()) {
            log::warn!("Could not prepare Vibe's catalog directory for removal: {error}");
        }
    }
}

#[cfg(unix)]
mod writable {
    use std::ffi::CStr;
    use std::fs::File;
    use std::path::Path;

    use nix::dir::Dir;
    use nix::errno::Errno;
    use nix::fcntl::{self, OFlag};
    use nix::sys::stat::{self, Mode};

    const FLAGS: OFlag = OFlag::O_RDONLY
        .union(OFlag::O_DIRECTORY)
        .union(OFlag::O_NOFOLLOW)
        .union(OFlag::O_CLOEXEC);

    pub(super) fn open(path: &Path) -> std::io::Result<()> {
        unlock(File::from(fcntl::open(path, FLAGS, Mode::empty())?))
    }

    fn unlock(directory: File) -> std::io::Result<()> {
        stat::fchmod(&directory, Mode::S_IRWXU)?;
        for entry in Dir::from_fd(directory.try_clone()?.into())? {
            let name = entry?;
            let name: &CStr = name.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            match fcntl::openat(&directory, name, FLAGS, Mode::empty()) {
                Ok(child) => unlock(File::from(child))?,
                Err(Errno::ENOTDIR | Errno::ELOOP) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_read_only_package_is_removed_without_following_its_links() {
        let outside = tempfile::tempdir().expect("outside directory");
        let scratch = ProbeDir::new().expect("probe directory");
        let root = scratch.path().to_owned();
        let package = root.join("package");
        fs::create_dir(&package).expect("package folder");
        fs::write(package.join("config.toml"), "").expect("package file");
        symlink(outside.path(), package.join("outside")).expect("link");
        fs::set_permissions(&package, fs::Permissions::from_mode(0o500)).expect("read-only package");
        fs::set_permissions(outside.path(), fs::Permissions::from_mode(0o755)).expect("outside mode");

        drop(scratch);

        assert!(!root.exists());
        assert_eq!(
            outside
                .path()
                .metadata()
                .expect("outside directory")
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
    }
}
