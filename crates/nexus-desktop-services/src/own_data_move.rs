//! Linux: this build's own files left the install folder.
//!
//! They used to live in `<data>/nexus-desktop-gpui`, the folder the install command and the updater use for the app
//! itself. An update replaces that folder, so it deleted the files. [`crate::paths::own_data_dir`] is now a folder of
//! its own. At launch [`run`] moves the files an older copy left in the install folder, and in the folder an update
//! set aside (`.nexus-desktop-gpui.old`, which [`crate::updates::install::clean_up`] deletes later).
//!
//! Only the names in [`FILES`] move: the install folder also holds the package, which is not ours to touch. The list
//! is the set of names older builds wrote. Files that later builds add start in the new folder.

use std::io;
use std::path::Path;

/// Every name an older build kept in its own data folder.
const FILES: &[&str] = &[
    "agent-cli",
    "bottom-panel.json",
    "client-errors.jsonl",
    "client-notices.json",
    "editor-choice",
    "guest-id",
    "install-id",
    "last-crash.counted",
    "last-crash.json",
    "library-layout",
    "org-handles.json",
    "project-groups.json",
    "projects-accounts.json",
    "projects-mode.json",
    "resources.jsonl",
    "resources.jsonl.old",
    "sidebar-team",
    "ui-stalls.log",
    "ui-stalls.log.old",
    "usage-day.json",
];

fn is_own_file(name: &str) -> bool {
    FILES.contains(&name) || (name.starts_with("keychain-moves-") && name.ends_with(".json"))
}

/// Move the app's own files from `from` into `to`. A file already in `to` stays, and so does the one in `from`.
/// A missing `from` is fine. One file that fails does not stop the others; the first error is returned.
pub fn move_files(from: &Path, to: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(from) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut failed = None;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                log::warn!("could not read {}: {error}", from.display());
                failed.get_or_insert(error);
                continue;
            }
        };
        if let Err(error) = move_one(&entry, to) {
            log::warn!("could not move {}: {error}", entry.path().display());
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Move one entry when it is one of the app's files. Anything else is left alone and counts as done.
fn move_one(entry: &std::fs::DirEntry, to: &Path) -> io::Result<()> {
    let name = entry.file_name();
    let Some(name) = name.to_str().filter(|name| is_own_file(name)) else {
        return Ok(());
    };
    // A link is not a file the app wrote.
    if entry.file_type()?.is_symlink() {
        return Ok(());
    }
    let target = to.join(name);
    // shortcut: this check and the rename are not atomic. A second launch in the same instant could replace a
    // file. Both launches move the same bytes from the same place, so nothing is lost.
    if target.symlink_metadata().is_ok() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    match std::fs::rename(entry.path(), &target) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => copy_and_remove(&entry.path(), &target),
        done => done,
    }
}

/// `rename` cannot cross file systems: the folder an update set aside is beside the install folder, which may be on
/// another disk than the data folder. Copy, then delete the original. A failed copy leaves the original in place.
fn copy_and_remove(from: &Path, to: &Path) -> io::Result<()> {
    if let Err(error) = copy_tree(from, to) {
        // Half a copy must not look like the file on the next launch.
        remove_any(to).ok();
        return Err(error);
    }
    remove_any(from)
}

/// shortcut: a link inside a copied folder is skipped, so it goes with the original. The app's folders hold no links.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

fn remove_any(path: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// At launch, before anything reads the app's files: bring them from the install folder and from the folder an update
/// set aside. The install folder goes first, so a file the new copy already has wins.
pub fn run() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let (Some(from), Some(to)) = (crate::paths::legacy_own_data_dir(), crate::paths::own_data_dir()) else {
        return;
    };
    let aside = std::env::current_exe()
        .ok()
        .filter(|exe| crate::updates::install::packaged(exe))
        .and_then(|exe| crate::updates::install::aside(&exe));
    move_in(&from, &to, aside.as_deref());
}

/// The moves of [`run`]: from the old folder, then from the one an update set aside, then the old folder goes.
fn move_in(legacy: &Path, own: &Path, aside: Option<&Path>) {
    for source in std::iter::once(legacy).chain(aside) {
        if let Err(error) = move_files(source, own) {
            log::warn!("own files in {}: {error}", source.display());
        }
    }
    remove_empty_legacy(legacy);
}

/// The install command refuses a folder that is not a Nexus install, so an app's leftover folder would block it.
/// Remove the old folder when it is not an install and nothing is left in it (`remove_dir` fails on a folder with files).
fn remove_empty_legacy(legacy: &Path) {
    if crate::updates::install::packaged(&legacy.join(crate::updates::install::BIN)) {
        return;
    }
    match std::fs::remove_dir(legacy) {
        Ok(()) => {}
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty) => {}
        Err(error) => log::warn!("could not remove {}: {error}", legacy.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn it_moves_the_apps_files_and_leaves_the_package() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("install"), root.path().join("own"));
        write(&from, "project-groups.json", "groups");
        write(&from, "keychain-moves-old.json", "moves");
        write(&from, "libcef.so", "package");
        write(&from, "install.sh", "package");

        move_files(&from, &to).unwrap();

        assert_eq!(
            std::fs::read_to_string(to.join("project-groups.json")).unwrap(),
            "groups"
        );
        assert_eq!(
            std::fs::read_to_string(to.join("keychain-moves-old.json")).unwrap(),
            "moves"
        );
        assert!(!from.join("project-groups.json").exists());
        assert!(from.join("libcef.so").is_file() && from.join("install.sh").is_file());
        assert!(!to.join("libcef.so").exists());
    }

    #[test]
    fn a_file_in_the_new_folder_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("own"));
        write(&from, "guest-id", "old");
        write(&to, "guest-id", "new");

        move_files(&from, &to).unwrap();

        assert_eq!(std::fs::read_to_string(to.join("guest-id")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(from.join("guest-id")).unwrap(), "old");
    }

    #[test]
    fn a_missing_folder_is_not_an_error() {
        let root = tempfile::tempdir().unwrap();
        move_files(&root.path().join("none"), &root.path().join("own")).unwrap();
        assert!(!root.path().join("own").exists());
    }

    #[test]
    fn a_copy_across_disks_keeps_the_content_and_removes_the_original() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("agent-cli"), root.path().join("own").join("agent-cli"));
        write(&from.join("nested"), "config", "kept");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();

        copy_and_remove(&from, &to).unwrap();

        assert_eq!(
            std::fs::read_to_string(to.join("nested").join("config")).unwrap(),
            "kept"
        );
        assert!(!from.exists());
    }

    #[test]
    fn the_old_folder_goes_when_it_is_not_an_install_and_empty() {
        let root = tempfile::tempdir().unwrap();
        let (legacy, own) = (root.path().join("old"), root.path().join("own"));
        write(&legacy, "project-groups.json", "groups");

        move_in(&legacy, &own, None);

        assert_eq!(
            std::fs::read_to_string(own.join("project-groups.json")).unwrap(),
            "groups"
        );
        assert!(!legacy.exists());
    }

    #[test]
    fn the_old_folder_stays_while_something_is_left_in_it() {
        let root = tempfile::tempdir().unwrap();
        let (legacy, own) = (root.path().join("old"), root.path().join("own"));
        write(&legacy, "project-groups.json", "groups");
        write(&legacy, "notes.txt", "not ours");

        move_in(&legacy, &own, None);

        assert!(legacy.join("notes.txt").is_file());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_install_folder_stays() {
        let root = tempfile::tempdir().unwrap();
        let (legacy, own) = (root.path().join("install"), root.path().join("own"));
        write(&legacy, "libcef.so", "package");
        write(&legacy, "install.sh", "package");
        write(&legacy, "project-groups.json", "groups");

        move_in(&legacy, &own, None);

        assert!(legacy.join("libcef.so").is_file());
        assert!(own.join("project-groups.json").is_file());
    }

    /// `FILES` copies names that other code keeps. Each of those names must be in it, or a file stays behind.
    #[test]
    fn every_named_file_of_other_code_is_listed() {
        use crate::org_rename::{ACCOUNTS_FILE, GROUPS_FILE, HANDLES_FILE, MODES_FILE};
        use nexus_desktop_core::{crash, daily_active, signals};
        let named = [
            daily_active::ID_FILE,
            daily_active::STATE_FILE,
            crash::FILE,
            signals::QUEUE_FILE,
            signals::COUNTED_CRASH_FILE,
            crate::client_notices::FILE,
            HANDLES_FILE,
            GROUPS_FILE,
            MODES_FILE,
            ACCOUNTS_FILE,
            nexus_resources::recorder::LOG,
            nexus_resources::recorder::OLD_LOG,
            nexus_desktop_core::agent_cli_config::DIR,
        ];
        for name in named {
            assert!(is_own_file(name), "{name} is missing from FILES");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_where_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("own"));
        std::fs::create_dir_all(&from).unwrap();
        std::os::unix::fs::symlink(root.path().join("elsewhere"), from.join("guest-id")).unwrap();

        move_files(&from, &to).unwrap();

        assert!(from.join("guest-id").symlink_metadata().is_ok());
        assert!(!to.join("guest-id").exists());
    }
}
