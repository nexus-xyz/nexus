use std::{fs, io, path::Path};

use serde_json::{Map, Value};

use super::read_file;

#[derive(Default)]
struct Policy {
    present: bool,
    merge: bool,
    enabled: Option<bool>,
}

#[cfg(target_os = "macos")]
pub(super) fn sandbox_enabled(profile: &Path) -> io::Result<Option<bool>> {
    let mdm = mdm_policy();
    let files = file_policy(Path::new("/Library/Application Support/ClaudeCode"))?;
    let cached = super::read_settings(&profile.join("remote-settings.json"))
        .as_ref()
        .and_then(super::enabled);
    Ok(sandbox_requirement(mdm, files, cached))
}

fn sandbox_requirement(mdm: Policy, files: Policy, cached: Option<bool>) -> Option<bool> {
    let local = if mdm.present && !mdm.merge {
        mdm.enabled
    } else {
        mdm.enabled.or(files.enabled)
    };
    // The cache can flag a conflict, but cannot change a trusted sandbox setting.
    local.or(cached.filter(|enabled| *enabled))
}

fn file_policy(directory: &Path) -> io::Result<Policy> {
    let drop_ins = directory.join("managed-settings.d");
    let mut paths = match fs::read_dir(&drop_ins) {
        Ok(entries) => entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()
            .map_err(|error| policy_error(&drop_ins, error))?,
        Err(error) if absent(&drop_ins, &error) => Vec::new(),
        Err(error) => return Err(policy_error(&drop_ins, error)),
    };
    paths.retain(|path| {
        path.extension().is_some_and(|ext| ext == "json")
            && path
                .file_name()
                .is_some_and(|name| !name.as_encoded_bytes().starts_with(b"."))
    });
    paths.sort_unstable();

    let mut combined = Policy::default();
    for path in std::iter::once(directory.join("managed-settings.json")).chain(paths) {
        let bytes = match read_file(&path) {
            Ok(bytes) => bytes,
            Err(error) if absent(&path, &error) => continue,
            Err(error) => return Err(policy_error(&path, error)),
        };
        if bytes.is_empty() {
            continue;
        }
        let values: Map<String, Value> = serde_json::from_slice(&bytes).map_err(|error| policy_error(&path, error))?;
        if let Some(sandbox) = values.get("sandbox") {
            let sandbox = sandbox
                .as_object()
                .ok_or_else(|| policy_error(&path, "Expected a sandbox object."))?;
            if let Some(enabled) = sandbox.get("enabled") {
                combined.enabled = Some(
                    enabled
                        .as_bool()
                        .ok_or_else(|| policy_error(&path, "Expected a Boolean sandbox.enabled value."))?,
                );
            }
        }
    }
    Ok(combined)
}

fn absent(path: &Path, error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
        && fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

fn policy_error(path: &Path, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!(
        "Nexus could not read Claude Code's managed settings at {}. Ask your administrator to check the file. {error}",
        path.display()
    ))
}

#[cfg(target_os = "macos")]
fn mdm_policy() -> Policy {
    use objc2::AnyThread;
    use objc2_foundation::{NSNumber, NSString, NSUserDefaults};

    let domain = NSString::from_str("com.anthropic.claudecode");
    let Some(preferences) = NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&domain)) else {
        return Policy::default();
    };
    let forced = |key: &NSString| preferences.objectIsForcedForKey_inDomain(key, &domain);
    let key = NSString::from_str("sandbox");
    let enabled = forced(&key)
        .then(|| preferences.dictionaryForKey(&key))
        .flatten()
        .and_then(|sandbox| sandbox.objectForKey(&NSString::from_str("enabled")))
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .map(|value| value.boolValue());
    let behavior = NSString::from_str("managedSourcesBehavior");
    let merge = forced(&behavior)
        && preferences
            .stringForKey(&behavior)
            .is_some_and(|value| value.to_string() == "merge");
    let present = preferences.dictionaryRepresentation().allKeys().iter().any(|key| {
        !matches!(
            key.to_string().as_str(),
            "managedSourcesBehavior" | "wslInheritsWindowsSettings"
        ) && forced(&key)
    });
    Policy {
        enabled,
        merge,
        present,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_managed_sources_control_the_requirement() {
        let mdm = |enabled, merge| Policy {
            present: true,
            enabled,
            merge,
        };
        let file = || Policy {
            enabled: Some(true),
            ..Policy::default()
        };
        assert_eq!(
            sandbox_requirement(mdm(Some(false), true), file(), Some(true)),
            Some(false)
        );
        assert_eq!(sandbox_requirement(mdm(None, false), file(), None), None);
        assert_eq!(sandbox_requirement(mdm(None, true), file(), Some(false)), Some(true));
        assert_eq!(sandbox_requirement(Policy::default(), file(), Some(false)), Some(true));
        assert_eq!(
            sandbox_requirement(Policy::default(), Policy::default(), Some(true)),
            Some(true)
        );
        assert_eq!(
            sandbox_requirement(Policy::default(), Policy::default(), Some(false)),
            None
        );
    }

    #[test]
    fn managed_drop_ins_apply_in_order_and_any_invalid_file_stops_loading() {
        let folder = tempfile::tempdir().expect("fixture");
        let base = folder.path().join("managed-settings.json");
        let drops = folder.path().join("managed-settings.d");
        fs::create_dir(&drops).expect("fixture");
        fs::write(&base, r#"{"sandbox":{"enabled":true}}"#).expect("fixture");
        fs::write(drops.join("20-sandbox.json"), r#"{"sandbox":{"enabled":false}}"#).expect("fixture");
        fs::write(drops.join("10-sandbox.json"), r#"{"sandbox":{"enabled":true}}"#).expect("fixture");
        assert_eq!(file_policy(folder.path()).expect("fixture").enabled, Some(false));
        fs::write(&base, "invalid").expect("fixture");
        let error = file_policy(folder.path()).err().expect("reject the broken base file");
        assert!(error.to_string().contains(&base.display().to_string()));
    }
}
