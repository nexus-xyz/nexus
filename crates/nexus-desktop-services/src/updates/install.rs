//! Installing a verified update, per platform, as `packaging/` builds each package:
//!
//! - Linux: the `.tar.xz` folder. The new folder is unpacked beside this one, then takes its place, so the launcher entry
//!   (`install.sh`) still points at the same path. The old folder is removed at the next launch.
//! - Windows: the NSIS installer. It runs silently with `/UPDATE` after this app quits, then starts the app again. The
//!   thin installer first checks the installed CEF (`/CHECKCEF`) while this app runs, then keeps it (`/KEEPCEF`).
//! - macOS: mount the verified `.dmg`, stage and validate its app bundle, then replace this bundle and relaunch it. A
//!   thin image's app gets this bundle's CEF framework before the check.
// Moved from the app, which allows `std::process::Command::new`. `nexus_workbench::process::command` would hide a
// console window on Windows: a change of its own, not part of the move.
#![allow(clippy::disallowed_methods)]

#[cfg(target_os = "macos")]
mod macos;

use std::path::{Path, PathBuf};

use nexus_desktop_updates::cef::Files;
use nexus_desktop_updates::http::System;

/// This computer's system as the feed's `next` names the oldest one (`http::System`). It may run a system command.
pub fn system() -> System {
    if cfg!(target_os = "linux") {
        return System {
            name: "glibc",
            version: glibc(),
        };
    }
    System {
        name: if cfg!(windows) { "Windows" } else { "macOS" },
        version: nexus_desktop_core::crash::read_os_version(),
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn glibc() -> Option<String> {
    // SAFETY: glibc returns its own version, a constant NUL-terminated string.
    let version = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    version.to_str().ok().map(str::to_string)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn glibc() -> Option<String> {
    None
}

/// Whether this copy is our Linux package as a system package or an AppImage holds it: CEF beside the binary, without
/// `install.sh` (packaging/linux/README.md). It does not update itself.
pub fn system_package(exe: &Path) -> bool {
    cfg!(target_os = "linux")
        && exe
            .parent()
            .is_some_and(|dir| dir.join("libcef.so").is_file() && !dir.join("install.sh").exists())
        && !exe.components().any(|part| part.as_os_str() == "target")
}

/// What starts the app again once this copy quits.
#[derive(Debug, PartialEq, Eq)]
pub struct Relaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Started as the app itself, which waits for this copy to quit (`single_instance::claim_after_restart`).
    pub restarted: bool,
}

impl Relaunch {
    pub fn start(&self) -> std::io::Result<()> {
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.args);
        if self.restarted {
            command.env("NEXUS_RESTARTED", "1");
        }
        command.spawn().map(drop)
    }
}

/// The binary's name in every package.
const BIN: &str = if cfg!(windows) {
    "nexus-desktop-gpui.exe"
} else {
    "nexus-desktop-gpui"
};

/// Whether this copy runs from a package this updater can replace: the unpacked Linux folder (CEF and `install.sh`
/// beside the binary), the Windows install folder (with its uninstaller), or a macOS app bundle. A build run from
/// `target/` is not.
pub fn packaged(exe: &Path) -> bool {
    let Some(dir) = exe.parent() else {
        return false;
    };
    if cfg!(target_os = "linux") {
        dir.join("libcef.so").is_file() && dir.join("install.sh").is_file()
    } else if cfg!(windows) {
        dir.join("uninstall.exe").is_file()
    } else if cfg!(target_os = "macos") {
        dir.ends_with("Contents/MacOS")
    } else {
        false
    }
}

/// Whether this platform installs a thin package (one without CEF) by reusing this copy's CEF: Linux grafts this
/// folder's CEF files into the unpacked package (`cef::graft`), the thin Windows installer keeps the installed ones
/// (`thin_installer`), and macOS copies this bundle's CEF framework into the staged app (`macos::graft`).
const REUSES_CEF: bool = cfg!(any(target_os = "linux", windows, target_os = "macos"));

/// The thin Windows installer's exit code when the installed CEF is not the one it needs (`CEF_MISMATCH` in
/// packaging/windows/installer.nsi).
const CEF_MISMATCH: i32 = 3;

/// The id of this copy's CEF (`cef::Files::id`), for a thin update. `None` takes the full package: this platform
/// can't install a thin one, or this copy has no readable CEF list.
pub fn installed_cef(exe: &Path) -> Option<String> {
    if !REUSES_CEF {
        return None;
    }
    // Beside the binary, but in the bundle's `Contents/Resources` on macOS.
    #[cfg(target_os = "macos")]
    let files = macos::installed_cef(exe);
    #[cfg(not(target_os = "macos"))]
    let files = Files::read(exe.parent()?);
    match files {
        Ok(files) => files.map(|files| files.id().to_string()),
        Err(error) => {
            eprintln!("nexus-updates: no thin updates: {error}");
            None
        }
    }
}

/// Install `bytes`, the verified package for `version`, for this copy at `exe`. Linux replaces the folder now; Windows
/// writes the installer, which runs after this copy quits. macOS replaces the app bundle now. A `thin` package has no
/// CEF: it installs only where this copy's CEF is reused, and fails otherwise, so the full package is fetched instead.
pub fn install(exe: &Path, bytes: &[u8], version: &str, thin: bool) -> Result<Relaunch, String> {
    if thin && !REUSES_CEF {
        return Err("This system can't install an update without CEF.".into());
    }
    if cfg!(target_os = "linux") {
        replace_folder(exe, bytes, thin)
    } else if cfg!(windows) {
        if thin {
            // Before anything is written: this copy's CEF files must still match its list.
            let dir = exe.parent().ok_or("This copy's folder is unknown.")?;
            Files::read(dir)?.ok_or("This copy has no CEF list.")?.verify(dir)?;
        }
        let setup = std::env::temp_dir().join(format!("nexus-desktop-{version}-setup.exe"));
        std::fs::write(&setup, bytes).map_err(|error| format!("Couldn't save the installer: {error}."))?;
        let mut args = vec!["/S".to_string(), "/UPDATE".to_string()];
        if thin {
            thin_installer(&setup)?;
            args.push("/KEEPCEF".into());
        }
        Ok(Relaunch {
            program: setup,
            args,
            restarted: false,
        })
    } else if cfg!(target_os = "macos") {
        #[cfg(target_os = "macos")]
        {
            macos::install(exe, bytes, version, thin)
        }
        #[cfg(not(target_os = "macos"))]
        unreachable!();
    } else {
        Err("This build can't install updates on this system. Download the new version instead.".into())
    }
}

/// Ask the thin Windows installer at `setup` whether the installed CEF is the one it needs (`/S /CHECKCEF`), while
/// this copy still runs: it changes nothing. On `CEF_MISMATCH`, or any other failure, the full package is fetched.
fn thin_installer(setup: &Path) -> Result<(), String> {
    let status = std::process::Command::new(setup)
        .args(["/S", "/CHECKCEF"])
        .status()
        .map_err(|error| format!("Couldn't run the installer's CEF check: {error}."))?;
    match status.code() {
        Some(0) => Ok(()),
        Some(CEF_MISMATCH) => Err("The update needs another CEF than this copy has.".into()),
        _ => Err(format!("The installer's CEF check failed ({status}).")),
    }
}

/// The sibling folders an update uses: `.<name>.update` while unpacking, `.<name>.old` for the replaced copy.
fn siblings(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let name = dir.file_name()?.to_str()?;
    let parent = dir.parent()?;
    Some((
        parent.join(format!(".{name}.update")),
        parent.join(format!(".{name}.old")),
    ))
}

/// Remove the folder an earlier update replaced. Called at launch; nothing else runs from it then.
pub fn clean_up(exe: &Path) {
    if let Some((staging, old)) = exe.parent().and_then(siblings) {
        let _ = std::fs::remove_dir_all(staging);
        let _ = std::fs::remove_dir_all(old);
    }
}

/// Unpack the tarball beside this folder, then swap the folders. A running binary keeps its files open on Linux, so
/// this copy runs on until it quits. A `thin` tarball gets this folder's CEF files first, each checked against the
/// package's CEF list: any mismatch fails before the swap, and this folder stays as it was.
fn replace_folder(exe: &Path, bytes: &[u8], thin: bool) -> Result<Relaunch, String> {
    let dir = exe.parent().ok_or("This copy's folder is unknown.")?;
    let (staging, old) = siblings(dir).ok_or("This copy's folder is unknown.")?;
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&old);
    std::fs::create_dir_all(&staging).map_err(|error| {
        format!(
            "Couldn't write beside {}: {error}. Move the app to a folder you can write to.",
            dir.display()
        )
    })?;
    let result = unpack(&staging, bytes).and_then(|unpacked| {
        if thin {
            nexus_desktop_updates::cef::graft(dir, &unpacked)?;
        }
        std::fs::rename(dir, &old).map_err(|error| format!("Couldn't move the old version aside: {error}."))?;
        if let Err(error) = std::fs::rename(&unpacked, dir) {
            let _ = std::fs::rename(&old, dir);
            return Err(format!("Couldn't move the new version in place: {error}."));
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&staging);
    result?;
    Ok(Relaunch {
        program: dir.join(BIN),
        args: Vec::new(),
        restarted: true,
    })
}

/// Unpack the `.tar.xz` into `staging` with the system's `tar`, and return its one top folder, which holds the binary.
fn unpack(staging: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let archive = staging.join("update.tar.xz");
    std::fs::write(&archive, bytes).map_err(|error| format!("Couldn't save the update: {error}."))?;
    let status = std::process::Command::new("tar")
        .arg("-xJf")
        .arg(&archive)
        .arg("-C")
        .arg(staging)
        .arg("--no-same-owner")
        .status()
        .map_err(|error| format!("Couldn't run tar to unpack the update: {error}."))?;
    let _ = std::fs::remove_file(&archive);
    if !status.success() {
        return Err("The update could not be unpacked.".into());
    }
    let mut folders = std::fs::read_dir(staging)
        .map_err(|error| format!("Couldn't read the unpacked update: {error}."))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir());
    let (Some(folder), None) = (folders.next(), folders.next()) else {
        return Err("The update has an unexpected layout.".into());
    };
    if !folder.join(BIN).is_file() {
        return Err("The update has no app in it.".into());
    }
    Ok(folder)
}

#[cfg(test)]
mod system_tests {
    use super::*;

    /// Read from the computer that runs the test: a version that the guard cannot use would keep everybody there from
    /// the app after this one.
    #[test]
    fn this_computers_system_is_read_as_the_feed_names_one() {
        let system = system();
        let (name, oldest) = if cfg!(windows) {
            ("Windows", "10.0")
        } else if cfg!(target_os = "macos") {
            ("macOS", "11.0")
        } else {
            ("glibc", "2.17")
        };
        assert_eq!(system.name, name);
        let version = system.version.expect("the system's version");
        assert!(nexus_desktop_updates::manifest::opens_on(oldest, &version), "{version}");
        assert!(
            !nexus_desktop_updates::manifest::opens_on("99.0", &version),
            "{version}"
        );
    }
}

#[cfg(test)]
mod thin_tests {
    use super::*;

    /// Where this copy's CEF is not reused, no check asks for a thin package, and one that arrives anyway is refused
    /// before anything is written, so the full package is fetched instead.
    #[test]
    fn a_thin_package_is_refused_where_cef_is_not_reused() {
        if REUSES_CEF {
            return;
        }
        let exe = std::env::temp_dir().join("nexus-thin-refused").join(BIN);
        assert_eq!(installed_cef(&exe), None);
        assert_eq!(
            install(&exe, b"thin", "9.9.9", true),
            Err("This system can't install an update without CEF.".into())
        );
        assert!(!exe.parent().unwrap().exists());
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use nexus_desktop_updates::cef;

    use super::*;

    /// A temp install folder with the exe and `libcef.dll`, and its CEF list when `listed`.
    fn folder(tag: &str, listed: bool) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-thin-windows-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(BIN), "old").unwrap();
        std::fs::write(dir.join("libcef.dll"), "cef").unwrap();
        if listed {
            let list = cef::list(&dir, "156.0.15", &["libcef.dll"]).unwrap();
            std::fs::write(dir.join(cef::FILE), list).unwrap();
        }
        dir
    }

    /// A thin installer is refused before it is written when this copy's CEF has no list or a file no longer matches it.
    #[test]
    fn a_thin_installer_needs_this_copys_cef_intact() {
        let setup = std::env::temp_dir().join("nexus-desktop-9.9.8-setup.exe");
        let _ = std::fs::remove_file(&setup);
        let bare = folder("bare", false);
        assert_eq!(
            install(&bare.join(BIN), b"thin", "9.9.8", true),
            Err("This copy has no CEF list.".into())
        );
        let listed = folder("damaged", true);
        assert!(installed_cef(&listed.join(BIN)).is_some_and(|id| id.starts_with("156.0.15+")));
        std::fs::write(listed.join("libcef.dll"), "damaged").unwrap();
        assert_eq!(
            install(&listed.join(BIN), b"thin", "9.9.8", true),
            Err("libcef.dll does not match the CEF list.".into())
        );
        assert!(!setup.exists());
        let _ = std::fs::remove_dir_all(bare);
        let _ = std::fs::remove_dir_all(listed);
    }

    /// The installer's CEF check decides: 0 installs thin, `CEF_MISMATCH` or any other code takes the full package.
    #[test]
    fn the_thin_installers_exit_code_decides() {
        let dir = std::env::temp_dir().join(format!("nexus-thin-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let check = |code: i32| {
            let script = dir.join(format!("setup-{code}.cmd"));
            std::fs::write(&script, format!("@exit /b {code}\r\n")).unwrap();
            thin_installer(&script)
        };
        assert_eq!(check(0), Ok(()));
        assert_eq!(
            check(CEF_MISMATCH),
            Err("The update needs another CEF than this copy has.".into())
        );
        assert!(
            check(2)
                .expect_err("another failure")
                .starts_with("The installer's CEF check failed")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use nexus_desktop_updates::cef;

    use super::*;

    /// A temp folder laid out as an unpacked package: `<root>/<name>/nexus-desktop-gpui`, CEF and `install.sh`.
    struct Install {
        root: PathBuf,
    }

    impl Install {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!("nexus-gpui-install-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Install { root }
        }

        fn package(&self, name: &str, marker: &str) -> PathBuf {
            let dir = self.root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(BIN), marker).unwrap();
            std::fs::write(dir.join("libcef.so"), "").unwrap();
            std::fs::write(dir.join("install.sh"), "").unwrap();
            dir
        }

        /// A `.tar.xz` of a package folder holding `marker` in its binary, as `packaging/package.sh` makes one.
        fn tarball(&self, marker: &str) -> Vec<u8> {
            self.tarball_with(marker, None)
        }

        /// The same, with `list` as its `cef-version.txt` and no CEF files: a thin package.
        fn tarball_with(&self, marker: &str, list: Option<&str>) -> Vec<u8> {
            let source = self.root.join("source");
            let name = "nexus-desktop-9.9.9-linux-x86_64";
            let _ = std::fs::remove_dir_all(&source);
            std::fs::create_dir_all(source.join(name)).unwrap();
            std::fs::write(source.join(name).join(BIN), marker).unwrap();
            if let Some(list) = list {
                std::fs::write(source.join(name).join(cef::FILE), list).unwrap();
            }
            let out = self.root.join("update.tar.xz");
            let status = std::process::Command::new("tar")
                .arg("-cJf")
                .arg(&out)
                .arg("-C")
                .arg(&source)
                .arg(name)
                .status()
                .unwrap();
            assert!(status.success());
            let bytes = std::fs::read(&out).unwrap();
            std::fs::remove_dir_all(&source).unwrap();
            std::fs::remove_file(&out).unwrap();
            bytes
        }
    }

    impl Drop for Install {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_tarball_replaces_the_folder_and_restarts_from_the_same_path() {
        let folder = Install::new("swap");
        let dir = folder.package("Nexus", "old");
        let exe = dir.join(BIN);
        assert!(packaged(&exe));
        assert!(!packaged(Path::new("/tmp/target/debug/nexus-desktop-gpui")));

        let relaunch = install(&exe, &folder.tarball("new"), "9.9.9", false).expect("installed");
        assert_eq!(
            relaunch,
            Relaunch {
                program: exe.clone(),
                args: Vec::new(),
                restarted: true
            }
        );
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        let old = folder.root.join(".Nexus.old");
        assert_eq!(std::fs::read_to_string(old.join(BIN)).unwrap(), "old");
        assert!(!folder.root.join(".Nexus.update").exists());
        clean_up(&exe);
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
    }

    #[test]
    fn a_broken_tarball_leaves_the_running_folder_alone() {
        let folder = Install::new("broken");
        let dir = folder.package("Nexus", "old");
        let exe = dir.join(BIN);
        let error = install(&exe, b"not a tarball", "9.9.9", false).expect_err("refused");
        assert_eq!(error, "The update could not be unpacked.");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
        assert!(!folder.root.join(".Nexus.update").exists());
        assert!(!folder.root.join(".Nexus.old").exists());
    }

    /// The running folder with its CEF list (`libcef.so` holds `cef`), and that list.
    fn with_cef(dir: &Path, cef: &str) -> String {
        std::fs::write(dir.join("libcef.so"), cef).unwrap();
        let list = cef::list(dir, "156.0.15", &["libcef.so"]).unwrap();
        std::fs::write(dir.join(cef::FILE), &list).unwrap();
        list
    }

    #[test]
    fn a_thin_tarball_keeps_this_folders_cef() {
        let folder = Install::new("thin");
        let dir = folder.package("Nexus", "old");
        let exe = dir.join(BIN);
        let list = with_cef(&dir, "cef");
        assert_eq!(installed_cef(&exe).as_deref(), Some(list.lines().next().unwrap()));
        install(&exe, &folder.tarball_with("new", Some(list.as_str())), "9.9.9", true).expect("installed");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("libcef.so")).unwrap(), "cef");
        assert!(!folder.root.join(".Nexus.update").exists());
    }

    /// A thin tarball for another CEF, or over a damaged CEF file, fails before the swap: the running folder stays.
    #[test]
    fn a_thin_tarball_that_does_not_fit_leaves_the_running_folder_alone() {
        let folder = Install::new("thin-mismatch");
        let dir = folder.package("Nexus", "old");
        let exe = dir.join(BIN);
        let other = with_cef(&dir, "another cef");
        let list = with_cef(&dir, "cef");
        let error =
            install(&exe, &folder.tarball_with("new", Some(other.as_str())), "9.9.9", true).expect_err("another CEF");
        assert!(error.starts_with("The update needs CEF "), "{error}");
        std::fs::write(dir.join("libcef.so"), "damaged").unwrap();
        let error =
            install(&exe, &folder.tarball_with("new", Some(list.as_str())), "9.9.9", true).expect_err("damaged");
        assert_eq!(error, "libcef.so does not match the CEF list.");
        // A thin package without a list cannot be matched.
        let error = install(&exe, &folder.tarball("new"), "9.9.9", true).expect_err("no list");
        assert_eq!(error, "The update has no CEF list.");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
        assert!(!folder.root.join(".Nexus.update").exists());
        assert!(!folder.root.join(".Nexus.old").exists());
    }
}
