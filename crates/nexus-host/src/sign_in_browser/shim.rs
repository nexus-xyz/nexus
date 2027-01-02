//! The browser shim in `~/.local/bin`, which comes first on a cloud machine's `PATH`. It never replaces a file that is
//! not its own: a person's own `xdg-open` stays.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use super::{MARKER, SHIM};

const SCRIPT: &str = include_str!("nexus-browser.sh");
/// The first lines of a shim that the host wrote.
const MANAGED: &str = "#!/bin/sh\n# Managed by nexus-host.\n";
/// The names that tools look for a browser by: xdg-utils', Debian's and Python's.
const NAMES: [&str; 4] = ["xdg-open", "www-browser", "x-www-browser", "sensible-browser"];

/// Installs the shim for `home` and marks `host_dir`: an agent's `BROWSER` names it from then on. Each name that a
/// file of the person's already has is left alone.
pub fn install(home: &Path, host_dir: &Path) -> Result<(), String> {
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
    write_shim(&bin.join(SHIM)).map_err(|error| format!("could not write {SHIM}: {error}"))?;
    for name in NAMES {
        if let Err(error) = link(&bin.join(name)) {
            eprintln!("nexus-host: the browser shim's {name}: {error}");
        }
    }
    fs::File::create(host_dir.join(MARKER)).map_err(|error| error.to_string())?;
    Ok(())
}

fn write_shim(shim: &Path) -> io::Result<()> {
    let existing = shim.symlink_metadata().ok();
    let ours = existing.as_ref().is_some_and(fs::Metadata::is_file)
        && fs::read_to_string(shim).is_ok_and(|text| text.starts_with(MANAGED));
    if existing.is_some() && !ours {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "a file of that name is not the host's",
        ));
    }
    let parent = shim.parent().ok_or(io::ErrorKind::NotFound)?;
    let file = tempfile::NamedTempFile::new_in(parent)?;
    fs::write(file.path(), SCRIPT)?;
    file.as_file().set_permissions(fs::Permissions::from_mode(0o755))?;
    file.persist(shim).map_err(|error| error.error)?;
    Ok(())
}

/// Points `name` at the shim, unless something else has that name.
fn link(name: &Path) -> io::Result<()> {
    // A link (to the shim or not) or a file already there stays as it is.
    if name.symlink_metadata().is_ok() {
        return Ok(());
    }
    std::os::unix::fs::symlink(SHIM, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shim_takes_each_free_name_and_leaves_the_persons_own() {
        let home = tempfile::tempdir().expect("home");
        let host = tempfile::tempdir().expect("host folder");
        let bin = home.path().join(".local/bin");
        fs::create_dir_all(&bin).expect("bin");
        fs::write(bin.join("xdg-open"), "#!/bin/sh\necho mine\n").expect("the person's xdg-open");

        install(home.path(), host.path()).expect("installed");
        // Twice changes nothing more.
        install(home.path(), host.path()).expect("installed again");

        let shim = fs::read_to_string(bin.join(SHIM)).expect("the shim");
        assert!(shim.starts_with(MANAGED));
        assert_eq!(
            fs::read_to_string(bin.join("xdg-open")).expect("kept"),
            "#!/bin/sh\necho mine\n"
        );
        for name in ["www-browser", "x-www-browser", "sensible-browser"] {
            assert_eq!(fs::read_link(bin.join(name)).expect(name), Path::new(SHIM));
        }
        assert!(host.path().join(MARKER).is_file());
    }

    #[test]
    fn a_file_of_the_persons_by_the_shims_name_stays() {
        let home = tempfile::tempdir().expect("home");
        let host = tempfile::tempdir().expect("host folder");
        let bin = home.path().join(".local/bin");
        fs::create_dir_all(&bin).expect("bin");
        fs::write(bin.join(SHIM), "mine").expect("the person's file");
        assert!(install(home.path(), host.path()).is_err());
        assert_eq!(fs::read_to_string(bin.join(SHIM)).expect("kept"), "mine");
        assert!(!host.path().join(MARKER).exists());
    }
}
