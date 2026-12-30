//! The host's version (`NEXUS_HOST_VERSION`): this crate's own `VERSION` file, plus the git short sha as every Nexus
//! binary has it. A build may set `NEXUS_DESKTOP_BUILD_VERSION` to give it another one. Never lower the file: a machine
//! keeps a running host that is the same or newer, and the repository's `VERSION` is another row of numbers.

// git runs at build time, not in the host: the console rule (clippy.toml) is not for it.
#![allow(clippy::disallowed_methods)]

include!("../../build/version.rs");

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    // Only for the `+<sha>` suffix.
    let (_, factory) = factory_version(&manifest.join("../nexus-client"));
    let sha = factory.split_once('+').map(|(_, sha)| sha.to_string());

    let file = manifest.join("VERSION");
    println!("cargo:rerun-if-changed={}", file.display());
    println!("cargo:rerun-if-env-changed=NEXUS_DESKTOP_BUILD_VERSION");
    let semver = match std::env::var("NEXUS_DESKTOP_BUILD_VERSION") {
        Ok(version) if !version.trim().is_empty() => version.trim().to_string(),
        _ => std::fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("{}: {error} (the host's version file)", file.display()))
            .trim()
            .to_string(),
    };
    if !is_semver(&semver) {
        panic!("host version {semver:?} is not a semver (MAJOR.MINOR.PATCH[-prerelease], no build)");
    }
    let version = match sha {
        Some(sha) => format!("{semver}+{sha}"),
        None => semver,
    };
    println!("cargo:rustc-env=NEXUS_HOST_VERSION={version}");
}

/// Whether `version` is `MAJOR.MINOR.PATCH` with an optional prerelease and no build.
fn is_semver(version: &str) -> bool {
    let core = version.split('-').next().unwrap_or_default();
    core.split('.').count() == 3
        && core
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}
