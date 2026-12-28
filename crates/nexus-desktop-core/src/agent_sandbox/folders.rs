//! The folders the sandbox opens again inside a closed one: each must be a real folder, never a link.

use std::io;
use std::path::Path;

/// Refuse links and non-folders at the entries of `~/.nexus` that the sandbox opens again.
pub fn check_reopened(nexus: &Path, create_pages: bool) -> io::Result<()> {
    for (name, create) in [("pages", create_pages), ("bin", false), ("lib", false)] {
        ensure_directory(&nexus.join(name), create)?;
    }
    Ok(())
}

/// Refuse a link or a non-folder at `path`. With `create`, make the folder when it is missing.
pub fn ensure_directory(path: &Path, create: bool) -> io::Result<()> {
    let metadata = std::fs::symlink_metadata(path).or_else(|error| {
        if error.kind() != io::ErrorKind::NotFound || !create {
            return Err(error);
        }
        nexus_client::config::create_private_dir(path)?;
        std::fs::symlink_metadata(path)
    });
    match metadata {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(()),
        result => Err(io::Error::other(match result {
            Ok(metadata) if metadata.is_symlink() => {
                format!("Replace the link at {} with a folder for the sandbox.", path.display())
            }
            Ok(_) => format!("The sandbox needs a directory at {}.", path.display()),
            Err(error) => format!("The sandbox cannot prepare {}. {error}", path.display()),
        })),
    }
}
