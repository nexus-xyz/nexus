use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use nix::errno::Errno;
use nix::fcntl::{OFlag, open, openat, readlinkat};
use nix::sys::stat::{FileStat, Mode, SFlag, fstat, mkdirat};

use super::{Plan, log_once, sandbox_start_error};

pub(super) fn settings_dir() -> Option<PathBuf> {
    use nexus_desktop_core::settings;
    crate::paths::person_dir(Path::new("config").join(settings::APP_IDENTIFIER), settings::config_dir)
}

/// Prepare owned folders before any agent starts, including for a probe.
pub(super) fn prepare(plan: &Plan) -> io::Result<()> {
    if let Some(config) = settings_dir() {
        path_for_mount(&config)?;
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
        && runtime.is_absolute()
    {
        path_for_mount(&runtime)?;
    }
    prepare_owned(plan)
}

pub(super) fn prepare_owned(plan: &Plan) -> io::Result<()> {
    for path in plan.closed.iter().chain(&plan.open) {
        resolve(path, true, Links::RootOnly)?;
    }
    for path in &plan.read_only {
        existing(path, Some(SFlag::S_IFDIR), false, Links::RootOnly)?;
    }
    Ok(())
}

/// Inspect each path before passing it to Bubblewrap. Only optional entries may be missing.
pub(super) fn checked_mounts(plan: &Plan) -> io::Result<Plan> {
    fn paths(paths: &[PathBuf], kind: Option<SFlag>, required: bool, links: Links) -> io::Result<Vec<PathBuf>> {
        let mut mounts = Vec::new();
        for path in paths {
            if let Some(real) = existing(path, kind, required, links)?
                && !mounts.contains(&real)
            {
                mounts.push(real);
            }
        }
        Ok(mounts)
    }

    let dirs = Some(SFlag::S_IFDIR);
    Ok(Plan {
        closed: paths(&plan.closed, dirs, true, Links::RootOnly)?,
        open: paths(&plan.open, dirs, true, Links::RootOnly)?,
        read_only: paths(&plan.read_only, dirs, false, Links::RootOnly)?,
        files: paths(&plan.files, None, false, Links::Any)?,
        runtime_dirs: paths(&plan.runtime_dirs, dirs, false, Links::Any)?,
    })
}

#[derive(Clone, Copy)]
enum Links {
    RootOnly,
    Any,
}

fn existing(path: &Path, kind: Option<SFlag>, required: bool, links: Links) -> io::Result<Option<PathBuf>> {
    match resolve(path, false, links)? {
        Some(entry) if kind.map_or(entry.kind() != SFlag::S_IFDIR, |kind| entry.kind() == kind) => Ok(Some(entry.path)),
        Some(_) => Err(path_error(path, "Restore the expected file or folder.")),
        None if required => Err(path_error(path, "Restore the folder and try again.")),
        None => Ok(None),
    }
}

fn path_error(path: &Path, remedy: &str) -> io::Error {
    sandbox_start_error(&format!("Nexus cannot cover {}. {remedy}", path.display()))
}

fn check_utf8(path: &Path) -> io::Result<()> {
    if path.to_str().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            path_error(path, "Use a path with valid UTF-8."),
        ));
    }
    Ok(())
}

fn path_for_mount(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(path_error(path, "Use an absolute path without parent references."));
    }
    check_utf8(path)
}

struct Entry {
    path: PathBuf,
    fd: OwnedFd,
    stat: FileStat,
    // An agent must also be unable to replace a directory above the link's parent.
    root_prefix: bool,
}

impl Entry {
    fn kind(&self) -> SFlag {
        SFlag::from_bits_truncate(self.stat.st_mode)
    }
}

pub(super) fn root_controls_link_parent(owner: u32, mode: u32) -> bool {
    owner == 0 && mode & 0o022 == 0
}

fn resolve(path: &Path, create: bool, links: Links) -> io::Result<Option<Entry>> {
    path_for_mount(path)?;
    walk(path, create, links, 0)
}

/// Resolve each component through directory descriptors. Check link targets separately from their optional suffixes.
fn walk(path: &Path, create: bool, links: Links, depth: usize) -> io::Result<Option<Entry>> {
    let error = |cause: Errno| {
        let remedy = format!("{cause}. Check this path and its parent folders.");
        io::Error::new(
            io::Error::from_raw_os_error(cause as i32).kind(),
            path_error(path, &remedy),
        )
    };
    let flags = OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let root = open("/", flags, Mode::empty()).map_err(error)?;
    let stat = fstat(&root).map_err(error)?;
    let mut current = Entry {
        path: PathBuf::from("/"),
        root_prefix: root_controls_link_parent(stat.st_uid, stat.st_mode),
        stat,
        fd: root,
    };
    for part in path.components().skip(1) {
        if current.kind() != SFlag::S_IFDIR {
            return Err(path_error(&current.path, "Restore the expected folder."));
        }
        let name = part.as_os_str();
        let next = match openat(&current.fd, name, flags, Mode::empty()) {
            Ok(next) => next,
            Err(Errno::ENOENT) if create => {
                mkdir_private(&current.fd, name).map_err(error)?;
                openat(&current.fd, name, flags, Mode::empty()).map_err(error)?
            }
            Err(Errno::ENOENT) => return Ok(None),
            Err(cause) => return Err(error(cause)),
        };
        let mut real = current.path.clone();
        if part == Component::ParentDir {
            real.pop();
        } else {
            real.push(name);
        }
        let stat = fstat(&next).map_err(error)?;
        let entry = Entry {
            path: real,
            root_prefix: current.root_prefix && root_controls_link_parent(stat.st_uid, stat.st_mode),
            stat,
            fd: next,
        };
        if entry.kind() == SFlag::S_IFLNK {
            if matches!(links, Links::RootOnly) && !current.root_prefix {
                let remedy = if settings_dir().as_deref() == Some(path) {
                    "Set XDG_CONFIG_HOME to the real configuration parent folder."
                } else {
                    "Use the real folder in place of the link."
                };
                return Err(path_error(&entry.path, &format!("This component is a link. {remedy}")));
            }
            if depth == 40 {
                return Err(path_error(&entry.path, "Resolve the chain of links and try again."));
            }
            let target = current.path.join(readlinkat(&entry.fd, "").map_err(error)?);
            check_utf8(&target)?;
            current = walk(&target, false, links, depth + 1)?
                .ok_or_else(|| path_error(&entry.path, "Restore this link's target."))?;
        } else {
            current = entry;
        }
    }
    if create && current.kind() != SFlag::S_IFDIR {
        return Err(path_error(&current.path, "Restore the expected folder."));
    }
    Ok(Some(current))
}

fn mkdir_private(parent: &OwnedFd, name: &OsStr) -> Result<(), Errno> {
    match mkdirat(parent, name, Mode::S_IRWXU) {
        Err(Errno::EEXIST) => Ok(()),
        result => result,
    }
}

/// Add reachable filesystem sockets and keep both spellings for Claude's rules.
pub(super) fn add_session_bus_paths(
    plan: &mut Plan,
    aliases: &mut Vec<PathBuf>,
    addresses: &OsStr,
    keyring: bool,
) -> io::Result<()> {
    let addresses = addresses
        .to_str()
        .ok_or_else(|| sandbox_start_error("DBUS_SESSION_BUS_ADDRESS is not valid UTF-8. Use a UTF-8 bus path."))?;
    for address in addresses.split(';').filter(|address| !address.is_empty()) {
        let path = address
            .strip_prefix("unix:")
            .and_then(|options| options.split(',').find_map(|option| option.strip_prefix("path=")))
            .map(|path| PathBuf::from(OsString::from_vec(percent_encoding::percent_decode_str(path).collect())));
        let problem = if let Some(path) = path.filter(|path| path.is_absolute()) {
            match resolve(&path, false, Links::RootOnly) {
                Ok(Some(entry)) if entry.kind() == SFlag::S_IFSOCK => {
                    if path != entry.path {
                        aliases.push(path);
                    }
                    if !plan.files.contains(&entry.path) {
                        plan.files.push(entry.path);
                    }
                    continue;
                }
                Ok(None) => format!("The session bus socket at {} is missing.", path.display()),
                Ok(Some(_)) => format!("The session bus path {} is not a socket.", path.display()),
                Err(error) if error.kind() == io::ErrorKind::InvalidData => return Err(error),
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    format!("Nexus cannot read the session bus socket at {}.", path.display())
                }
                Err(_) => format!("Nexus cannot cover the session bus socket at {}.", path.display()),
            }
        } else {
            "The session bus has an address without a filesystem socket path.".into()
        };
        if keyring {
            return Err(sandbox_start_error(&format!(
                "Nexus is set to use the Linux keyring. {problem} Use a session bus with a reachable filesystem socket."
            )));
        }
        static UNCOVERED_BUS: OnceLock<()> = OnceLock::new();
        log_once(&UNCOVERED_BUS, || {
            format!("agent sandbox: {problem} The bus may remain reachable.")
        });
    }
    Ok(())
}
