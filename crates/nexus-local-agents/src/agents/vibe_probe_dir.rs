use std::collections::HashMap;
use std::io;
use std::path::Path;

pub(super) struct ProbeDir {
    dir: Option<tempfile::TempDir>,
    #[cfg(unix)]
    mark: String,
}

impl ProbeDir {
    pub(super) fn new(env: &mut HashMap<String, String>) -> io::Result<Self> {
        let dir = tempfile::tempdir()?;
        #[cfg(unix)]
        let mark = {
            let mark = uuid::Uuid::new_v4().to_string();
            env.insert(PROBE_MARK.into(), mark.clone());
            mark
        };
        #[cfg(not(unix))]
        let _ = env;
        Ok(Self {
            dir: Some(dir),
            #[cfg(unix)]
            mark,
        })
    }

    pub(super) fn path(&self) -> &Path {
        self.dir.as_ref().expect("owns the probe directory").path()
    }

    pub(super) async fn finish(mut self) {
        if let Some(job) = self.schedule_cleanup()
            && let Err(error) = job.await
        {
            log::warn!("Could not clean up the Vibe catalog probe: {error}");
        }
    }

    fn schedule_cleanup(&mut self) -> Option<tokio::task::JoinHandle<()>> {
        let dir = self.dir.take()?;
        #[cfg(unix)]
        let mark = std::mem::take(&mut self.mark);
        Some(nexus_task::spawn_blocking(move || {
            #[cfg(unix)]
            {
                end_marked(&mark);
                // Vibe's temporary package cache contains read-only directories.
                if let Err(error) = writable::open(dir.path()) {
                    log::warn!("Could not prepare Vibe's catalog directory for removal: {error}");
                }
            }
            if let Err(error) = dir.close() {
                log::warn!("Could not remove Vibe's catalog directory: {error}");
            }
        }))
    }
}

impl Drop for ProbeDir {
    fn drop(&mut self) {
        // A canceled read drops the child before scheduling the remaining cleanup.
        drop(self.schedule_cleanup());
    }
}

// Some descendants of a probe run in a process group of their own.
#[cfg(unix)]
const PROBE_MARK: &str = "NEXUS_VIBE_CATALOG_PROBE";

#[cfg(unix)]
fn end_marked(mark: &str) {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    use std::time::{Duration, Instant};

    let found = nexus_process_tree::with_env(PROBE_MARK, |value| value == mark);
    let marked = |pid| nexus_process_tree::has_env(pid, PROBE_MARK, mark);
    for &pid in &found {
        if marked(pid)
            && let Ok(pid) = i32::try_from(pid)
        {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        }
    }
    let until = Instant::now() + Duration::from_millis(100);
    while Instant::now() < until && found.iter().copied().any(marked) {
        std::thread::sleep(Duration::from_millis(10));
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
                Err(Errno::ENOTDIR | Errno::ELOOP | Errno::ENOENT) => {}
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

    #[tokio::test]
    async fn a_read_only_package_is_removed_without_following_its_links() {
        let outside = tempfile::tempdir().expect("outside directory");
        let scratch = ProbeDir::new(&mut HashMap::new()).expect("probe directory");
        let root = scratch.path().to_owned();
        let package = root.join("package");
        fs::create_dir(&package).expect("package folder");
        fs::write(package.join("config.toml"), "").expect("package file");
        symlink(outside.path(), package.join("outside")).expect("link");
        fs::set_permissions(&package, fs::Permissions::from_mode(0o500)).expect("read-only package");
        fs::set_permissions(outside.path(), fs::Permissions::from_mode(0o755)).expect("outside mode");

        scratch.finish().await;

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
