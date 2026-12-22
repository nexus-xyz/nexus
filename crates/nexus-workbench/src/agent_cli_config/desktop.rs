//! The Desktop profile's protected CLI config and model context.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{DIR, EmptyConfig, FILE, SESSIONS, session_id, valid_id, var};
use crate::private_fs;

const ROOT: &str = "desktop-agent-state";
const POLICY: &str = "legacy-sessions";

/// Give the window and background service the same profile and migration decision.
pub async fn prepare_launch(
    spawn: &mut crate::process::Spawn,
    home: PathBuf,
    data: PathBuf,
    sandbox: bool,
) -> Result<Option<ContextReset>, String> {
    let mut prepared = spawn.clone();
    let (prepared, missing) = nexus_task::spawn_blocking(move || {
        let missing = prepare(&mut prepared, &home, &data, sandbox).map_err(|error| {
            format!("Nexus could not open its agent state. Check your home folder permissions and try again. {error}")
        })?;
        Ok::<_, String>((prepared, missing))
    })
    .await
    .map_err(|error| error.to_string())??;
    *spawn = prepared;
    Ok(missing)
}

/// The pending notice for a session whose prior model context was skipped.
#[derive(Debug)]
pub struct ContextReset(PathBuf);

impl ContextReset {
    pub(crate) fn started(self) -> io::Result<()> {
        match fs::remove_file(self.0) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

/// Prepare the Desktop Nexus agent's config and carry the named CLI conversation.
pub fn prepare(
    spawn: &mut crate::process::Spawn,
    home: &Path,
    data: &Path,
    sandbox: bool,
) -> io::Result<Option<ContextReset>> {
    let resolved = absolute_home(home)?;
    if sandbox {
        check_sandbox_home(home, &resolved)?;
    }
    prepare_in(spawn, &resolved, data, sandbox)
}

fn prepare_in(
    spawn: &mut crate::process::Spawn,
    home: &Path,
    data: &Path,
    sandbox: bool,
) -> io::Result<Option<ContextReset>> {
    let nexus = home.join(".nexus");
    ensure_dir(&nexus, false)?;
    #[cfg(unix)]
    if sandbox {
        check_sandbox_directory(&nexus)?;
    }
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
    check_session_file(&lock)?;
    lock.lock()?;
    if missing_directory(&profile)? {
        initialize(&profile, data, sandbox)?;
    }
    check_directory(&profile, true)?;
    let config = profile.join(FILE);
    check_session_file(&open_regular(&config, OpenOptions::new().read(true))?)?;
    check_directory(&profile.join(SESSIONS), true)?;
    let mut policy = String::new();
    let mut policy_file = open_regular(&profile.join(POLICY), OpenOptions::new().read(true))?;
    check_session_file(&policy_file)?;
    policy_file.read_to_string(&mut policy)?;
    let skipped = match policy.as_str() {
        "skipped" => true,
        "copied" => false,
        _ => return Err(ErrorKind::InvalidData.into()),
    };
    let mut context_reset = None;
    if let Some(id) = session_id(&spawn.args) {
        let name = format!("{id}.json");
        let target = profile.join(SESSIONS).join(&name);
        let existing = regular_if_present(&target)?;
        if let Some(file) = &existing {
            check_session_file(file)?;
            #[cfg(unix)]
            file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        }
        if skipped {
            let marker = target.with_extension("context-reset");
            if regular_if_present(&marker)?.is_some() {
                context_reset = Some(ContextReset(marker));
            } else if existing.is_none() {
                // Carrying a CLI copy must not clear the notice before an agent accepts the launch.
                private_fs::write(&marker, b"")?;
                context_reset = Some(ContextReset(marker));
            }
        }
        drop(existing);
        let source = cli_sessions(home, spawn, sandbox)?;
        if (sandbox
            || !legacy_sessions(data)
                .iter()
                .any(|legacy| source == *legacy || legacy.canonicalize().is_ok_and(|resolved| source == resolved)))
            && let Some(source) = SourceDirectory::open(&source)?
            && let Some(file) = source.file(&name)?
        {
            copy_if_newer(file, &target, None)?;
        }
    }
    let config = config.to_str().ok_or(ErrorKind::InvalidInput)?;
    EmptyConfig(config.to_owned()).apply(&mut spawn.env);
    Ok(context_reset)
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

        let uid = geteuid().as_raw();
        if uid == 0 {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "Run Nexus as a regular user to use the agent sandbox.",
            ));
        }
        if home != resolved {
            return Err(unsafe_directory(home));
        }
        check_sandbox_directory(home)?;
        for parent in home.ancestors().skip(1) {
            if !stable_ancestor(fs::metadata(parent)?.uid(), uid, access(parent, AccessFlags::W_OK)) {
                return Err(unsafe_directory(parent));
            }
        }
    }
    #[cfg(windows)]
    {
        portable::pin_directories(home)?;
        let _ = resolved;
    }
    Ok(())
}

#[cfg(unix)]
fn stable_ancestor(owner: u32, uid: u32, access: nix::Result<()>) -> bool {
    owner != uid && matches!(access, Err(nix::errno::Errno::EACCES | nix::errno::Errno::EROFS))
}

#[cfg(unix)]
fn unsafe_directory(path: &Path) -> io::Error {
    io::Error::new(
        ErrorKind::PermissionDenied,
        format!(
            "Nexus cannot protect {}. Set HOME to your real home folder and check that its parents cannot be changed by your account.",
            path.display()
        ),
    )
}

#[cfg(unix)]
fn check_sandbox_directory(path: &Path) -> io::Result<()> {
    if !owner_has_private_access(&fs::symlink_metadata(path)?, 0o022) {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "Nexus cannot protect {}. Make it writable only by your account.",
                path.display()
            ),
        ));
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use crate::acp_profile::registry_files::{AclPolicy, check_directory_acl};
        check_directory_acl(path, AclPolicy::NoExternalWrites).map_err(|_| unsafe_directory(path))?;
    }
    Ok(())
}

fn cli_sessions(home: &Path, spawn: &crate::process::Spawn, sandbox: bool) -> io::Result<PathBuf> {
    let fallback = home.join(".nexus/factory").join(SESSIONS);
    if sandbox {
        return Ok(fallback);
    }
    let Some(config) = var(&spawn.env, super::CONFIG_ENV) else {
        return Ok(fallback);
    };
    let config = spawn.cwd.join(config);
    let folder = config.parent().ok_or(ErrorKind::InvalidInput)?;
    match folder.canonicalize() {
        Ok(folder) => Ok(folder.join(SESSIONS)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(folder.join(SESSIONS)),
        Err(error) => Err(error),
    }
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

fn legacy_sessions(data: &Path) -> [PathBuf; 2] {
    [data.with_file_name("nexus-desktop-gpui"), data.to_path_buf()].map(|dir| dir.join(DIR).join(SESSIONS))
}

/// Publish one decision and its complete copy. A later launcher never considers legacy writes.
fn initialize(profile: &Path, data: &Path, sandbox: bool) -> io::Result<()> {
    let staged = profile.with_extension("staged");
    if !missing_directory(&staged)? {
        fs::remove_dir_all(&staged)?;
    }
    private_fs::create_dir(&staged)?;
    let result = (|| {
        let sessions = staged.join(SESSIONS);
        private_fs::create_dir(&sessions)?;
        if !sandbox {
            // The window and service used separate legacy folders beside the same Desktop store.
            for legacy in legacy_sessions(data) {
                if let Some(source) = SourceDirectory::open(&legacy)? {
                    source.copy_sessions(&sessions)?;
                }
            }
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

fn copy_legacy(source: io::Result<Option<File>>, name: &str, to: &Path) -> io::Result<()> {
    match source {
        Ok(Some(file)) => copy_if_newer(file, &to.join(name), Some(name)),
        Ok(None) => Ok(()),
        Err(error) => {
            eprintln!("Could not read the legacy Nexus agent session {name}. {error}");
            Ok(())
        }
    }
}

fn copy_if_newer(mut source: File, target: &Path, legacy: Option<&str>) -> io::Result<()> {
    let modified = match source.metadata().and_then(|metadata| metadata.modified()) {
        Ok(modified) => modified,
        Err(error) if legacy.is_some() => {
            eprintln!(
                "Could not read the legacy Nexus agent session {}. {error}",
                target.display()
            );
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    if let Some(file) = regular_if_present(target)?
        && file.metadata()?.modified()? >= modified
    {
        return Ok(());
    }
    let staged = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    let done = (|| {
        let mut output = private_options().write(true).create_new(true).open(&staged)?;
        if let Some(name) = legacy {
            let mut buffer = [0; 8192];
            loop {
                match source.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => output.write_all(&buffer[..read])?,
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(error) => {
                        eprintln!("Could not read the legacy Nexus agent session {name}. {error}");
                        return Ok(false);
                    }
                }
            }
        } else {
            io::copy(&mut source, &mut output)?;
        }
        output.set_modified(modified)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&staged, target)?;
        Ok(true)
    })();
    if !matches!(done, Ok(true)) {
        let _ = fs::remove_file(&staged);
    }
    done.map(|_| ())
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
    if !owner_has_private_access(&metadata, if private { 0o077 } else { 0 }) {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            format!("Make {} private to your account.", path.display()),
        ));
    }
    #[cfg(all(target_os = "macos", not(test)))]
    if private {
        use crate::acp_profile::registry_files::{AclPolicy, check_directory_acl};
        check_directory_acl(path, AclPolicy::NoExtendedAcl).map_err(|_| unsafe_directory(path))?;
    }
    #[cfg(windows)]
    let _ = private;
    Ok(())
}

fn check_session_file(file: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        if !owner_has_private_access(&metadata, 0) || metadata.nlink() != 1 {
            return Err(ErrorKind::InvalidData.into());
        }
    }
    #[cfg(windows)]
    if nexus_process_tree::restricted::file_link_count(file)? != 1 {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(unix)]
fn owner_has_private_access(metadata: &Metadata, forbidden: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.uid() == nix::unistd::geteuid().as_raw() && metadata.mode() & forbidden == 0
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
#[cfg(windows)]
mod portable;
#[cfg(windows)]
use portable::SourceDirectory;

#[cfg(test)]
mod tests;
