//! The Desktop profile's protected CLI config and model context.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{CONFIG_ENV, EmptyConfig, FILE, SESSIONS, session_id, valid_id, var};
use crate::private_fs;

const ROOT: &str = "desktop-agent-state";
const POLICY: &str = "legacy-sessions";

/// Prepare the Desktop Nexus agent's config and carry the named CLI conversation.
/// Return true if the sandbox skipped legacy history and the conversation has no protected copy.
pub fn prepare(
    spawn: &mut crate::process::Spawn,
    home: &Path,
    data: &Path,
    legacy: &Path,
    sandbox: bool,
) -> io::Result<bool> {
    let resolved = absolute_home(home)?;
    if sandbox {
        check_sandbox_home(home, &resolved)?;
    }
    prepare_in(spawn, &resolved, data, legacy, sandbox)
}

fn prepare_in(
    spawn: &mut crate::process::Spawn,
    home: &Path,
    data: &Path,
    legacy: &Path,
    sandbox: bool,
) -> io::Result<bool> {
    let nexus = home.join(".nexus");
    ensure_dir(&nexus, false)?;
    let root = nexus.join(ROOT);
    ensure_dir(&root, true)?;
    #[cfg(windows)]
    {
        let _parents = portable::pin_directories(&root)?;
        nexus_process_tree::restricted::make_private_directory(&root)?;
    }
    let profile = profile_dir(&root, data)?;
    let lock_path = profile.with_extension("lock");
    let lock = open_regular(
        &lock_path,
        private_options().read(true).write(true).create(true).truncate(false),
    )?;
    check_private_file(&lock.metadata()?)?;
    lock.lock()?;
    if missing_directory(&profile)? {
        initialize(&root, &profile, legacy, sandbox)?;
    }
    check_directory(&profile, true)?;
    let config = profile.join(FILE);
    check_private_file(&open_regular(&config, OpenOptions::new().read(true))?.metadata()?)?;
    check_directory(&profile.join(SESSIONS), true)?;
    let mut policy = String::new();
    use std::io::Read as _;
    let mut policy_file = open_regular(&profile.join(POLICY), OpenOptions::new().read(true))?;
    check_private_file(&policy_file.metadata()?)?;
    policy_file.read_to_string(&mut policy)?;
    let skipped = match policy.as_str() {
        "skipped" => true,
        "copied" => false,
        _ => return Err(ErrorKind::InvalidData.into()),
    };
    let mut missing_context = false;
    if let Some(id) = session_id(&spawn.args) {
        let name = format!("{id}.json");
        let target = profile.join(SESSIONS).join(&name);
        if let Some(source) = SourceDirectory::open(&nexus.join("factory").join(SESSIONS))?
            && let Some(file) = source.file(&name)?
        {
            check_private_file(&file.metadata()?)?;
            copy_if_newer(file, &target)?;
        }
        let target = regular_if_present(&target)?;
        if let Some(file) = &target {
            check_private_file(&file.metadata()?)?;
        }
        missing_context = skipped && target.is_none();
    }
    let config = config.to_str().ok_or(ErrorKind::InvalidInput)?;
    EmptyConfig(config.to_owned()).apply(&mut spawn.env);
    Ok(missing_context)
}

/// Keep a custom config out of the Nexus process when it is outside the protected CLI store.
pub fn restrict_cli_config(spawn: &mut crate::process::Spawn, home: &Path) -> io::Result<()> {
    let resolved = absolute_home(home)?;
    check_sandbox_home(home, &resolved)?;
    let nexus = resolved.join(".nexus");
    let cli = nexus.join("factory");
    ensure_dir(&nexus, false)?;
    let config = cli.join(FILE);
    if !missing_directory(&cli)? {
        if let Some(file) = regular_if_present(&config)? {
            check_private_file(&file.metadata()?)?;
        }
        let sessions = cli.join(SESSIONS);
        if !missing_directory(&sessions)?
            && let Some(id) = session_id(&spawn.args)
            && let Some(file) = regular_if_present(&sessions.join(format!("{id}.json")))?
        {
            check_private_file(&file.metadata()?)?;
        }
    }
    if var(&spawn.env, CONFIG_ENV).is_some_and(|path| Path::new(&path) != config) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Unset NEXUS_CONFIG or turn on NEXUS_DESKTOP_AGENT_EMPTY_CLI_CONFIG and try again.",
        ));
    }
    let config = config.to_str().ok_or(ErrorKind::InvalidInput)?;
    EmptyConfig(config.to_owned()).apply(&mut spawn.env);
    Ok(())
}

/// Keep the closed Windows root and its ancestors in place for the life of a restricted process.
#[cfg(windows)]
pub fn hold_sandbox_root(home: &Path) -> io::Result<Vec<File>> {
    portable::pin_directories(&home.join(".nexus"))
}

fn absolute_home(home: &Path) -> io::Result<PathBuf> {
    if !home.is_absolute() || home.components().any(|part| part == Component::ParentDir) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let resolved = home.canonicalize()?;
    check_directory(&resolved, false)?;
    Ok(resolved)
}

fn check_sandbox_home(home: &Path, resolved: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use nix::unistd::{AccessFlags, access, geteuid};
        use std::os::unix::fs::MetadataExt;

        let stable = home == resolved
            && home.ancestors().skip(1).all(|parent| {
                fs::metadata(parent).is_ok_and(|metadata| metadata.uid() != geteuid().as_raw())
                    && matches!(access(parent, AccessFlags::W_OK), Err(nix::errno::Errno::EACCES))
            });
        if !stable {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "Set HOME to a direct path to your user profile and try again.",
            ));
        }
    }
    #[cfg(windows)]
    {
        portable::pin_directories(home)?;
        let _ = resolved;
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (home, resolved);
    Ok(())
}

fn profile_dir(root: &Path, data: &Path) -> io::Result<PathBuf> {
    if !data.is_absolute() || data.components().any(|part| part == Component::ParentDir) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let data: PathBuf = data.components().collect();
    let name = Sha256::digest(data.as_os_str().as_encoded_bytes());
    let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(root.join(name))
}

/// Publish one decision and its complete copy. A later launcher never considers legacy writes.
fn initialize(root: &Path, profile: &Path, legacy: &Path, sandbox: bool) -> io::Result<()> {
    let staged = root.join(format!(".{}", uuid::Uuid::new_v4().simple()));
    private_fs::create_dir(&staged)?;
    let result = (|| {
        let sessions = staged.join(SESSIONS);
        private_fs::create_dir(&sessions)?;
        if !sandbox && let Some(source) = SourceDirectory::open(&legacy.join(SESSIONS))? {
            source.copy_sessions(&sessions)?;
        }
        private_fs::write(&staged.join(FILE), b"{}\n")?;
        private_fs::write(&staged.join(POLICY), if sandbox { b"skipped" } else { b"copied" })?;
        fs::rename(&staged, profile)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staged);
    }
    result
}

fn copy_if_newer(mut source: File, target: &Path) -> io::Result<()> {
    let modified = source.metadata()?.modified()?;
    if let Some(file) = regular_if_present(target)?
        && file.metadata()?.modified()? >= modified
    {
        return Ok(());
    }
    let staged = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    let done = (|| {
        let mut output = private_options().write(true).create_new(true).open(&staged)?;
        io::copy(&mut source, &mut output)?;
        output.set_modified(modified)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&staged, target)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&staged);
    }
    done
}

fn ensure_dir(path: &Path, private: bool) -> io::Result<()> {
    if missing_directory(path)? {
        match private_fs::create_dir(path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    check_directory(path, private)
}

fn directory(metadata: &Metadata) -> bool {
    metadata.is_dir() && !reparse_point(metadata)
}

fn regular(metadata: &Metadata) -> bool {
    metadata.is_file() && !reparse_point(metadata)
}

#[cfg(windows)]
fn reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn reparse_point(_metadata: &Metadata) -> bool {
    false
}

fn missing_directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if directory(&metadata) => Ok(false),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
        Ok(_) => Err(ErrorKind::InvalidData.into()),
    }
}

fn check_directory(path: &Path, private: bool) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !directory(&metadata) {
        return Err(ErrorKind::InvalidData.into());
    }
    #[cfg(unix)]
    check_permissions(&metadata, if private { 0o077 } else { 0o022 })?;
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use crate::acp_profile::registry_files::{AclPolicy, check_directory_acl};
        let policy = if private {
            AclPolicy::NoExtendedAcl
        } else {
            AclPolicy::NoExternalWrites
        };
        check_directory_acl(path, policy)?;
    }
    #[cfg(not(unix))]
    let _ = private;
    Ok(())
}

fn check_private_file(metadata: &Metadata) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(ErrorKind::InvalidData.into());
        }
        check_permissions(metadata, 0o022)?;
    }
    #[cfg(not(unix))]
    let _ = metadata;
    Ok(())
}

#[cfg(unix)]
fn check_permissions(metadata: &Metadata, forbidden: u32) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    if metadata.uid() != nix::unistd::geteuid().as_raw() || metadata.mode() & forbidden != 0 {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn private_options() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn open_regular(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path)?;
    if !regular(&file.metadata()?) {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(file)
}

fn regular_if_present(path: &Path) -> io::Result<Option<File>> {
    match open_regular(path, OpenOptions::new().read(true)) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn session_name(name: &str) -> bool {
    name.strip_suffix(".json").is_some_and(valid_id)
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::SourceDirectory;
#[cfg(not(unix))]
mod portable;
#[cfg(not(unix))]
use portable::SourceDirectory;

#[cfg(test)]
mod tests;
