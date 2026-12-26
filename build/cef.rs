// `cef_dirs`: the folder of CEF's distribution (from `cef-dll-sys`, else under `CEF_PATH`) that holds `libcef`, and
// the folder of its resources. Included by the app's build script (rpath) and the `nexus-desktop-web` crate's
// (`NEXUS_CEF_RESOURCES`). Uses `Path` and `PathBuf`, which the including script brings into scope. None on macOS,
// where CEF is a framework the app loads from its bundle, and with no `CEF_PATH`. `copy_to_profile` puts CEF's files
// where binaries load them.

/// `cef-dll-sys` downloads CEF's binary distribution under `CEF_PATH` (`.cargo/config.toml`).
fn cef_dirs() -> Option<(PathBuf, PathBuf)> {
    println!("cargo::rerun-if-env-changed=CEF_PATH");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        return None;
    }
    // The folder `cef-dll-sys` resolved (a direct dependency of the including crate, so its build script has run).
    // Without it, the search under `CEF_PATH` could run before the download and find nothing.
    println!("cargo::rerun-if-env-changed=DEP_CEF_DLL_WRAPPER_CEF_DIR");
    let root = std::env::var_os("DEP_CEF_DLL_WRAPPER_CEF_DIR")
        .or_else(|| std::env::var_os("CEF_PATH"))
        .map(PathBuf::from)?;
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
        return None;
    };
    // `libcef.so` sits in `Release/`, its resources (`*.pak`, `icudtl.dat`, `locales/`) beside it or in
    // `Resources/`, depending on the distribution.
    let resources = [dir.join("../Resources"), dir.clone()]
        .into_iter()
        .find(|path| path.join("resources.pak").exists() || path.join("icudtl.dat").exists())
        .unwrap_or_else(|| dir.clone());
    let resources = resources.canonicalize().unwrap_or(resources);
    println!("cargo::rerun-if-changed={}", dir.display());
    Some((dir, resources))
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

/// Puts CEF's files (the folder's files and `locales/`) in the profile folder (`target/<profile>`), as `cef-dll-sys`
/// did up to Cargo 1.99: binaries and test binaries load `libcef` from there (Windows: beside the binary; `cargo test`:
/// on its library path). `cef-dll-sys` finds that folder three levels above its `OUT_DIR`, which Cargo 1.100's build
/// folder layout (`build/<crate>/<hash>/out`) made `target/<profile>/build`. This takes the folder above the `build`
/// folder the including crate's `OUT_DIR` sits in, either layout. A hard link where it can (`libcef.so` is 1.4 GB),
/// else a copy, staged and renamed into place. Files already there with the same size are left alone. Not on macOS (a
/// framework, from the app's bundle).
fn copy_to_profile(dir: &Path) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        return;
    }
    let Some(out_dir) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let Some(profile) = out_dir
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
    else {
        println!("cargo::warning=no build folder above {}; CEF is not copied", out_dir.display());
        return;
    };
    for (from, to) in [(dir.to_path_buf(), profile.to_path_buf()), (dir.join("locales"), profile.join("locales"))] {
        let Ok(entries) = std::fs::read_dir(&from) else {
            continue;
        };
        let _ = std::fs::create_dir_all(&to);
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let target = to.join(entry.file_name());
            if std::fs::metadata(&target).is_ok_and(|have| have.len() == meta.len()) {
                continue;
            }
            // Link or copy beside the target under a name only this build script uses, then rename over it. The
            // app's and `nexus-desktop-web`'s scripts can run at once: writing through an existing `target` could
            // truncate the cached download it is already a hard link to.
            let staged = to.join(format!(".{}.{}.tmp", entry.file_name().to_string_lossy(), std::process::id()));
            let _ = std::fs::remove_file(&staged);
            let placed = std::fs::hard_link(entry.path(), &staged)
                .or_else(|_| std::fs::copy(entry.path(), &staged).map(|_| ()))
                .and_then(|()| std::fs::rename(&staged, &target));
            if let Err(error) = placed {
                let _ = std::fs::remove_file(&staged);
                println!("cargo::warning=copy {} to {}: {error}", entry.path().display(), target.display());
            }
        }
    }
}
