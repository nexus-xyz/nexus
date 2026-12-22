use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use nix::errno::Errno;
use nix::fcntl::{OFlag, open, openat};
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
        inspect(path, true)?;
    }
    for path in &plan.read_only {
        existing(path, Some(SFlag::S_IFDIR), false)?;
    }
    Ok(())
}

/// Inspect each path before passing it to Bubblewrap. Only optional entries may be missing.
pub(super) fn checked_mounts(plan: &Plan) -> io::Result<Plan> {
    fn paths(paths: &[PathBuf], kind: Option<SFlag>, required: bool) -> io::Result<Vec<PathBuf>> {
        let mut mounts = Vec::new();
        for path in paths {
            if existing(path, kind, required)? {
                mounts.push(path.clone());
            }
        }
        Ok(mounts)
    }

    let dirs = Some(SFlag::S_IFDIR);
    Ok(Plan {
        closed: paths(&plan.closed, dirs, true)?,
        open: paths(&plan.open, dirs, true)?,
        read_only: paths(&plan.read_only, dirs, false)?,
        files: paths(&plan.files, None, false)?,
        runtime_dirs: paths(&plan.runtime_dirs, dirs, false)?,
    })
}

fn existing(path: &Path, kind: Option<SFlag>, required: bool) -> io::Result<bool> {
    match inspect(path, false)? {
        Some(actual) if kind.map_or(actual != SFlag::S_IFDIR, |kind| actual == kind) => Ok(true),
        Some(_) => Err(path_error(path, "Restore the expected file or folder.")),
        None if required => Err(path_error(path, "Restore the folder and try again.")),
        None => Ok(false),
    }
}

fn path_error(path: &Path, remedy: &str) -> io::Error {
    sandbox_start_error(&format!("Nexus cannot cover {}. {remedy}", path.display()))
}

fn path_for_mount(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(path_error(path, "Use an absolute path without parent references."));
    }
    if path.to_str().is_none() {
        return Err(path_error(path, "Use a path with valid UTF-8."));
    }
    Ok(())
}

/// Walk from the root without following links, including when creating a directory under an existing parent.
fn inspect(path: &Path, create: bool) -> io::Result<Option<SFlag>> {
    path_for_mount(path)?;
    let error = |cause: Errno| {
        let remedy = format!("{cause}. Check this path and its parent folders.");
        io::Error::new(
            io::Error::from_raw_os_error(cause as i32).kind(),
            path_error(path, &remedy),
        )
    };
    let flags = OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let mut current = open("/", flags, Mode::empty()).map_err(error)?;
    let mut parts = path.components().skip(1).peekable();
    while let Some(part) = parts.next() {
        let name = part.as_os_str();
        current = match openat(&current, name, flags, Mode::empty()) {
            Ok(next) => next,
            Err(Errno::ENOENT) if create => {
                mkdir_private(&current, name).map_err(error)?;
                openat(&current, name, flags, Mode::empty()).map_err(error)?
            }
            Err(Errno::ENOENT) => return Ok(None),
            Err(cause) => return Err(error(cause)),
        };
        let FileStat { st_mode, .. } = fstat(&current).map_err(error)?;
        let kind = SFlag::from_bits_truncate(st_mode);
        if kind == SFlag::S_IFLNK {
            return Err(path_error(path, "Replace links in this path with their real paths."));
        }
        if create || parts.peek().is_some() {
            if kind != SFlag::S_IFDIR {
                return Err(path_error(path, "Restore the expected folder."));
            }
        } else {
            return Ok(Some(kind));
        }
    }
    Ok(Some(SFlag::S_IFDIR))
}

fn mkdir_private(parent: &OwnedFd, name: &OsStr) -> Result<(), Errno> {
    match mkdirat(parent, name, Mode::S_IRWXU) {
        Err(Errno::EEXIST) => Ok(()),
        result => result,
    }
}

/// Cover each named socket. An uncovered address blocks launches that rely on the Secret Service.
pub(super) fn add_session_bus_paths(plan: &mut Plan, addresses: &OsStr, keyring: bool) -> io::Result<()> {
    let addresses = addresses
        .to_str()
        .ok_or_else(|| sandbox_start_error("DBUS_SESSION_BUS_ADDRESS is not valid UTF-8. Use a UTF-8 bus path."))?;
    let mut uncovered = false;
    for address in addresses.split(';').filter(|address| !address.is_empty()) {
        let path = address
            .strip_prefix("unix:")
            .and_then(|options| options.split(',').find_map(|option| option.strip_prefix("path=")))
            .map(|path| PathBuf::from(OsString::from_vec(percent_encoding::percent_decode_str(path).collect())));
        let Some(path) = path.filter(|path| path.is_absolute()) else {
            uncovered = true;
            continue;
        };
        match inspect(&path, false) {
            Ok(Some(SFlag::S_IFSOCK)) => {
                if !plan.files.contains(&path) {
                    plan.files.push(path);
                }
            }
            Ok(_) => uncovered = true,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => uncovered = true,
            Err(error) => return Err(error),
        }
    }
    if uncovered && keyring {
        return Err(sandbox_start_error(
            "Nexus uses the Linux keyring and cannot cover the session bus. Use a session bus with a filesystem socket.",
        ));
    }
    if uncovered {
        static UNCOVERED_BUS: OnceLock<()> = OnceLock::new();
        log_once(&UNCOVERED_BUS, || {
            "agent sandbox: some session bus addresses cannot be covered and remain reachable".into()
        });
    }
    Ok(())
}
