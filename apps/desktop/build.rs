//! Points the binary at CEF's files for development runs: `cef-dll-sys` downloads CEF's binary distribution under
//! `CEF_PATH` (`.cargo/config.toml`), and the binary needs `libcef` and its resources from there at run time. This
//! finds the folder that holds `libcef`, adds it to the binary's library path (rpath) and tells `src/web` where it is
//! (`NEXUS_CEF_DIR`). A shipped build copies CEF next to the binary instead, and finds it there through `$ORIGIN` on
//! Linux and the DLL search order on Windows (`packaging/`). On macOS CEF is a framework the app loads at run time from
//! its bundle (`src/web/mac.rs`), so there is nothing to link or point at here.
//!
//! It also names the Nexus host this build installs on a server (`NEXUS_HOST_VERSION`, `src/machines.rs`): this app's
//! own version and the git sha, as nexus-host's own build.rs makes them. The release builds the host with the same
//! `NEXUS_DESKTOP_BUILD_VERSION` and publishes it in this app's feed.
//!
//! And it stages the logos the app embeds with `held!` (`held_assets`): a mark that is not in the tree, as in the
//! open-source repo while Legal reviews third-party logos and Nexus's own marks, builds with a generic stand-in.

// git runs at build time, not in the app: the console rule is not for it.
#![allow(clippy::disallowed_methods)]

// `factory_version`: the git short sha every Nexus binary carries. It brings `Path` and `PathBuf`.
include!("../../build/version.rs");
// `held_assets`: the logos embedded with `held!`, shared with the `nexus-desktop-ui` crate's build script.
include!("../../build/held.rs");

fn main() {
    host_version();
    held_assets(
        &["../../crates/nexus-desktop-ui/src/assets.rs", "src/tray.rs"],
        "assets",
    );
    println!("cargo::rerun-if-env-changed=CEF_PATH");
    // A shipped build's `libcef.so` sits beside the binary. `$ORIGIN` comes first, so a package never loads a
    // development copy.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        return;
    }
    let Some(root) = std::env::var_os("CEF_PATH").map(PathBuf::from) else {
        return;
    };
    let library = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        "libcef.dll"
    } else {
        "libcef.so"
    };
    let Some(dir) = find(&root, library, 4) else {
        println!(
            "cargo::warning=no {library} under {}; web views will not start",
            root.display()
        );
        return;
    };
    // `libcef.so` sits in `Release/`, its resources (`*.pak`, `icudtl.dat`, `locales/`) beside it or in
    // `Resources/`, depending on the distribution.
    let resources = [dir.join("../Resources"), dir.clone()]
        .into_iter()
        .find(|path| path.join("resources.pak").exists() || path.join("icudtl.dat").exists())
        .unwrap_or_else(|| dir.clone());
    let resources = resources.canonicalize().unwrap_or(resources);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,{}", dir.display());
    }
    println!("cargo::rustc-env=NEXUS_CEF_DIR={}", dir.display());
    println!("cargo::rustc-env=NEXUS_CEF_RESOURCES={}", resources.display());
    println!("cargo::rerun-if-changed={}", dir.display());
}

/// The first folder under `root`, `depth` levels down at most, that holds `file`.
fn find(root: &Path, file: &str, depth: usize) -> Option<PathBuf> {
    if root.join(file).exists() {
        return root.canonicalize().ok();
    }
    if depth == 0 {
        return None;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    entries.sort();
    entries.into_iter().find_map(|path| find(&path, file, depth - 1))
}

/// `NEXUS_HOST_VERSION`: this build's version plus the git short sha, as nexus-host's build.rs makes it. A server's host
/// says this version in its hello. The version is `NEXUS_DESKTOP_BUILD_VERSION`, which the release sets for the app and
/// its host alike (`0.11.0-beta.3` for a beta), else `version` in Cargo.toml.
fn host_version() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let (_, factory) = factory_version(&manifest.join("../../crates/nexus-client"));
    let sha = factory.split_once('+').map(|(_, sha)| sha.to_string());
    println!("cargo::rerun-if-env-changed=NEXUS_DESKTOP_BUILD_VERSION");
    let semver = match std::env::var("NEXUS_DESKTOP_BUILD_VERSION") {
        Ok(version) if !version.trim().is_empty() => version.trim().to_string(),
        _ => std::env::var("CARGO_PKG_VERSION").unwrap_or_default(),
    };
    let version = match sha {
        Some(sha) => format!("{semver}+{sha}"),
        None => semver,
    };
    println!("cargo::rustc-env=NEXUS_HOST_VERSION={version}");
}
