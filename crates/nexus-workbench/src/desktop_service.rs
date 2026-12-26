//! Protected paths and credentials shared by the Desktop window and its service.

use std::fs::{File, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::os::unix::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::fcntl::{AtFlags, OFlag, open, openat};
use nix::sys::stat::{Mode, SFlag, fstat, fstatat, mkdirat};
use nix::unistd::geteuid;
use sha2::{Digest, Sha256};

const AUTH_LOCK: &str = "service-auth.lock";
const TOKEN: &str = "token";
pub const OUTSIDE_GRANTS: &str = "outside-access.json";
pub const SOCKET_FOLDER: &str = "run";

/// The protected paths for one Desktop data store.
#[derive(Clone, Debug)]
pub struct ProtectedPaths {
    home: PathBuf,
    store: String,
}

impl ProtectedPaths {
    pub fn new(home: &Path, data: &Path) -> io::Result<Self> {
        let home = home.canonicalize()?;
        let data = data_identity(data)?;
        let store = Sha256::digest(data.as_os_str().as_encoded_bytes());
        let store = store.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self { home, store })
    }

    fn store_name(&self) -> String {
        format!("store.{}", self.store)
    }

    fn socket_name(&self) -> String {
        format!("{}.sock", &self.store[..16])
    }

    fn socket_dir(&self) -> PathBuf {
        self.home.join(".nexus").join(SOCKET_FOLDER)
    }

    pub fn socket(&self) -> Result<PathBuf, String> {
        let path = self.socket_dir().join(self.socket_name());
        SocketAddr::from_pathname(&path)
            .map_err(|_| "The home folder path is too long for the protected background service socket.".to_string())?;
        Ok(path)
    }

    fn credentials_dir(&self, create: bool) -> io::Result<File> {
        self.open_directory(&["desktop-service-state", &self.store_name()], create)
    }

    fn open_directory(&self, parts: &[&str], create: bool) -> io::Result<File> {
        let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC | OFlag::O_NONBLOCK;
        let mut dir = open(&self.home, flags, Mode::empty())?;
        let mut path = self.home.clone();
        for (name, mask) in std::iter::once((".nexus", 0o022)).chain(parts.iter().map(|name| (*name, 0o077))) {
            path.push(name);
            let opened = match openat(&dir, name, flags, Mode::empty()) {
                Err(Errno::ENOENT) if create => match mkdirat(&dir, name, Mode::S_IRWXU) {
                    Ok(()) | Err(Errno::EEXIST) => openat(&dir, name, flags, Mode::empty()),
                    Err(error) => Err(error),
                },
                result => result,
            };
            let next = opened.map_err(|error| {
                let stat = fstatat(&dir, name, AtFlags::AT_SYMLINK_NOFOLLOW).ok();
                let reason = match stat {
                    Some(meta) if SFlag::from_bits_truncate(meta.st_mode) == SFlag::S_IFLNK => {
                        "It is a link. Restore a real folder at this path.".into()
                    }
                    Some(meta) if meta.st_uid != geteuid().as_raw() => "Your account must own this folder.".into(),
                    _ => format!("{error}. Check that this is a folder and your account can open it."),
                };
                directory_error(&path, error.into(), &reason)
            })?;
            let meta = fstat(&next)?;
            if meta.st_uid != geteuid().as_raw() {
                return Err(directory_error(
                    &path,
                    io::ErrorKind::PermissionDenied.into(),
                    "Your account must own this folder.",
                ));
            }
            if meta.st_mode & mask != 0 {
                let (reason, chmod) = if mask == 0o022 {
                    ("Other accounts can write to this folder.", "go-w")
                } else {
                    ("This folder grants access to other accounts.", "go-rwx")
                };
                let quoted = path.to_string_lossy().replace('\'', "'\\''");
                return Err(directory_error(
                    &path,
                    io::ErrorKind::PermissionDenied.into(),
                    &format!("{reason} Run chmod {chmod} '{quoted}'."),
                ));
            }
            dir = next;
        }
        Ok(dir.into())
    }

    /// Prepare outside access without reading legacy grants.
    pub fn outside_grants(&self) -> Result<PathBuf, String> {
        let dir = self.credentials_dir(true).map_err(|error| self.error(error))?;
        verify_if_present(&dir, OUTSIDE_GRANTS).map_err(|error| self.error(error))?;
        Ok(self
            .home
            .join(".nexus/desktop-service-state")
            .join(self.store_name())
            .join(OUTSIDE_GRANTS))
    }

    /// Prepare the protected listener and token while the host owns the data store.
    pub fn prepare(&self) -> Result<Prepared, String> {
        let socket = self.socket()?;
        self.prepare_at(socket).map_err(|error| self.error(error))
    }

    fn prepare_at(&self, socket: PathBuf) -> io::Result<Prepared> {
        let dir = self.credentials_dir(true)?;
        verify_if_present(&dir, OUTSIDE_GRANTS)?;
        let run = self.open_directory(&[SOCKET_FOLDER], true)?;
        let use_socket = private_file(
            &run,
            &format!("{}.lock", &self.store[..16]),
            OFlag::O_RDWR | OFlag::O_CREAT,
        )?;
        // Desktop windows never probe this lock. An exclusive holder already owns the socket name.
        use_socket.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => io::Error::new(io::ErrorKind::AddrInUse, "the protected socket is in use"),
            TryLockError::Error(error) => error,
        })?;
        let mut marker = private_file(&dir, AUTH_LOCK, OFlag::O_RDWR | OFlag::O_CREAT)?;
        lock_marker(&marker, || std::thread::sleep(Duration::from_millis(10)))?;
        let mut file = private_file(&dir, TOKEN, OFlag::O_RDWR | OFlag::O_CREAT)?;
        let token = match read_token(&mut file) {
            Ok(token) => token,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                let token = crate::orchestra::grant::new_token();
                file.set_len(0)?;
                file.rewind()?;
                file.write_all(token.as_bytes())?;
                token
            }
            Err(error) => return Err(error),
        };
        marker.set_len(0)?;
        writeln!(marker, "{}", std::process::id())?;
        Ok(Prepared {
            socket,
            token,
            _marker: marker,
            _socket: use_socket,
        })
    }

    /// Check the marker without reading the token. An invalid or stale marker is inactive.
    pub fn active_process(&self) -> Option<i32> {
        let dir = self.credentials_dir(false).ok()?;
        let mut file = private_file(&dir, AUTH_LOCK, OFlag::O_RDONLY).ok()?;
        if !matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)) {
            return None;
        }
        let mut pid = String::new();
        Read::by_ref(&mut file).take(32).read_to_string(&mut pid).ok()?;
        pid.trim()
            .parse()
            .ok()
            .filter(|pid| *pid > 0 && nix::sys::signal::kill(nix::unistd::Pid::from_raw(*pid), None).is_ok())
    }

    /// Validate the socket's directory and read the protected token from a checked file.
    pub fn token(&self) -> Result<String, String> {
        let read = || {
            self.open_directory(&[SOCKET_FOLDER], false)?;
            read_token(private_file(&self.credentials_dir(false)?, TOKEN, OFlag::O_RDONLY)?)
        };
        read().map_err(|error| self.error(error))
    }

    fn error(&self, error: io::Error) -> String {
        format!(
            "Nexus could not open its protected background service files under {}. Check that the folders and files are private. {error}",
            self.home.join(".nexus").display()
        )
    }
}

/// The Desktop service holds these locks until its protected listener closes.
pub struct Prepared {
    pub socket: PathBuf,
    pub token: String,
    _marker: File,
    _socket: File,
}

fn directory_error(path: &Path, error: io::Error, reason: &str) -> io::Error {
    io::Error::new(error.kind(), format!("Nexus cannot use {}. {reason}", path.display()))
}

fn lock_marker(file: &File, mut wait: impl FnMut()) -> io::Result<()> {
    // A window may hold the shared lock while it checks whether the service has started.
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) if started.elapsed() < Duration::from_millis(500) => wait(),
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "the protected service marker is still in use",
                ));
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn private_file(dir: &File, name: &str, flags: OFlag) -> io::Result<File> {
    let flags = flags | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let fd = openat(dir, name, flags, Mode::S_IRUSR | Mode::S_IWUSR)?;
    let meta = fstat(&fd)?;
    if SFlag::from_bits_truncate(meta.st_mode) != SFlag::S_IFREG
        || meta.st_uid != geteuid().as_raw()
        || meta.st_nlink != 1
        || meta.st_mode & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{name} must be a private regular file with one link"),
        ));
    }
    Ok(fd.into())
}

fn verify_if_present(dir: &File, name: &str) -> io::Result<()> {
    match private_file(dir, name, OFlag::O_RDONLY) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn read_token(file: impl Read) -> io::Result<String> {
    let mut token = String::new();
    file.take(4096).read_to_string(&mut token)?;
    let token = token.trim();
    if token.len() < 32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the protected service token is incomplete",
        ));
    }
    Ok(token.to_owned())
}

fn data_identity(data: &Path) -> io::Result<PathBuf> {
    let mut path = std::path::absolute(data)?;
    let mut missing = Vec::new();
    loop {
        match path.canonicalize() {
            Ok(mut real) => {
                real.extend(missing.into_iter().rev());
                return Ok(real);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = path.file_name().ok_or(error)?;
                missing.push(name.to_owned());
                path.pop();
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn fixture() -> (tempfile::TempDir, ProtectedPaths) {
        let home = tempfile::tempdir().expect("home");
        let paths = ProtectedPaths::new(home.path(), &home.path().join("data")).expect("profile");
        (home, paths)
    }

    #[test]
    fn prepare_refuses_linked_folders() {
        let (home, paths) = fixture();
        let outside = home.path().join("other");
        std::fs::create_dir(&outside).expect("target");
        symlink(&outside, home.path().join(".nexus")).expect("linked root");
        assert!(paths.prepare().is_err());
        assert!(outside.read_dir().expect("untouched target").next().is_none());
    }

    #[test]
    fn an_existing_writable_nexus_folder_gets_a_permission_remedy() {
        let (home, paths) = fixture();
        let nexus = home.path().join(".nexus");
        std::fs::create_dir(&nexus).expect("home folder");
        std::fs::set_permissions(&nexus, std::fs::Permissions::from_mode(0o775)).expect("group writable");
        let error = paths.prepare().err().expect("refuse group-writable folder");
        assert!(
            error.contains(&nexus.display().to_string()) && error.contains("chmod go-w"),
            "{error}"
        );
        assert_eq!(
            nexus.metadata().expect("untouched folder").permissions().mode() & 0o777,
            0o775
        );
    }

    #[test]
    fn the_marker_lock_retries_a_window_probe() {
        let (_home, paths) = fixture();
        let dir = paths.credentials_dir(true).expect("credential directory");
        let probe = private_file(&dir, AUTH_LOCK, OFlag::O_RDWR | OFlag::O_CREAT).expect("probe file");
        probe.lock_shared().expect("window holds its probe lock");
        let service = private_file(&dir, AUTH_LOCK, OFlag::O_RDWR).expect("service marker");
        let mut probe = Some(probe);
        lock_marker(&service, || {
            drop(
                probe
                    .take()
                    .expect("the service observes the probe lock before retrying"),
            );
        })
        .expect("the service takes the marker after the probe drops it");
        assert!(probe.is_none());
    }

    #[test]
    fn a_held_marker_fails_preparation_without_publishing() {
        let (_home, paths) = fixture();
        let dir = paths.credentials_dir(true).expect("credential directory");
        let marker = private_file(&dir, AUTH_LOCK, OFlag::O_RDWR | OFlag::O_CREAT).expect("marker");
        marker.lock().expect("hold the marker");
        let error = paths.prepare().err().expect("the exclusive holder keeps the marker");
        assert!(error.contains("marker is still in use"), "{error}");
        assert_eq!(marker.metadata().expect("unchanged marker").len(), 0);
    }

    #[test]
    fn prepare_refuses_public_or_hard_linked_tokens() {
        let (_home, paths) = fixture();
        let prepared = paths.prepare().expect("prepare");
        let token = paths.outside_grants().expect("grants path").with_file_name(TOKEN);
        drop(prepared);
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o644)).expect("public mode");
        assert!(paths.prepare().is_err());
        assert!(paths.token().is_err());
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).expect("private mode");
        std::fs::hard_link(&token, token.with_file_name("other")).expect("second name");
        assert!(paths.prepare().is_err());
        assert!(paths.token().is_err());
    }

    #[test]
    fn a_colliding_store_cannot_take_the_protected_socket() {
        let (_home, paths) = fixture();
        let prepared = paths.prepare().expect("prepare");
        let listener = std::os::unix::net::UnixListener::bind(&prepared.socket).expect("active listener");
        let mut other = paths.clone();
        other
            .store
            .replace_range(16..17, if &paths.store[16..17] == "0" { "1" } else { "0" });
        assert!(
            other
                .prepare()
                .err()
                .is_some_and(|error| error.contains("socket is in use"))
        );
        let _client = std::os::unix::net::UnixStream::connect(&prepared.socket).expect("original listener stays");
        listener.accept().expect("still accepts");
    }

    #[test]
    fn an_overlong_home_fails_before_creating_credentials() {
        let temp = tempfile::tempdir().expect("home parent");
        let home = temp.path().join("long-home".repeat(13));
        std::fs::create_dir(&home).expect("home");
        let paths = ProtectedPaths::new(&home, &home.join("data")).expect("profile");
        assert!(
            paths
                .prepare()
                .err()
                .is_some_and(|error| error.contains("home folder path is too long"))
        );
        assert!(!home.join(".nexus").exists());
    }

    #[test]
    fn protected_grants_start_fresh_and_follow_the_store() {
        let (home, paths) = fixture();
        let data = home.path().join("data");
        std::fs::create_dir(&data).expect("legacy data");
        let legacy = data.join(OUTSIDE_GRANTS);
        std::fs::write(&legacy, "old grants").expect("legacy grants");
        let alias = home.path().join("alias");
        symlink(&data, &alias).expect("store alias");
        let new = paths.outside_grants().expect("protected grants path");
        let aliased = ProtectedPaths::new(home.path(), &alias).expect("aliased store");
        assert_eq!(new, aliased.outside_grants().expect("same protected grants"));
        assert!(!new.exists());
        assert_eq!(
            std::fs::read_to_string(legacy).expect("legacy grants stay"),
            "old grants"
        );
    }
}
