use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use nexus_workbench::process::Spawn;
use serde_json::{Value, json};

const NOTICE: &str = "Claude Code's own sandbox is off in this session because the Nexus agent sandbox is on. Its network and file rules do not apply.";
const MANAGED_CONFLICT: &str = "Your organization's settings require Claude Code's own sandbox. It cannot run inside the Nexus agent sandbox on macOS. Unset NEXUS_DESKTOP_AGENT_SANDBOX and restart Nexus to use Claude Code.";
const INVALID_SETTINGS: &str = "Nexus could not read Claude Code's launch settings. Pass a JSON object or a path to a readable JSON settings file.";

#[cfg(target_os = "macos")]
pub(super) fn configure(spawn: &mut Spawn, home: &Path, session: bool) -> io::Result<Option<&'static str>> {
    let managed = managed_sandbox_enabled();
    configure_for_policy(spawn, home, session, managed)
}

fn configure_for_policy(
    spawn: &mut Spawn,
    home: &Path,
    session: bool,
    managed: Option<bool>,
) -> io::Result<Option<&'static str>> {
    if managed == Some(true) {
        return Err(io::Error::other(MANAGED_CONFLICT));
    }

    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, INVALID_SETTINGS);
    let mut original = spawn.args.iter();
    let mut args = Vec::with_capacity(spawn.args.len() + 2);
    let mut settings = None;
    while let Some(arg) = original.next() {
        if arg == "--" {
            args.push(arg.clone());
            args.extend(original.cloned());
            break;
        }
        let value = if arg == "--settings" {
            Some(original.next().ok_or_else(invalid)?.as_str())
        } else {
            arg.strip_prefix("--settings=")
        };
        if let Some(value) = value {
            settings = Some(value);
        } else {
            args.push(arg.clone());
        }
    }
    let mut settings = match settings {
        Some(value) if value.trim_start().starts_with('{') => serde_json::from_str(value).map_err(|_| invalid())?,
        Some(value) => read_settings(&spawn.cwd.join(value)).ok_or_else(invalid)?,
        None => json!({}),
    };
    let show_notice = session
        && managed
            .or_else(|| enabled(&settings))
            .or_else(|| user_or_project_enabled(spawn, home))
            == Some(true);

    let settings = settings.as_object_mut().ok_or_else(invalid)?;
    let sandbox = settings.entry("sandbox").or_insert_with(|| json!({}));
    sandbox
        .as_object_mut()
        .ok_or_else(invalid)?
        .insert("enabled".into(), Value::Bool(false));
    let settings = serde_json::to_string(settings)?;
    // This global flag must also reach subcommands such as auth login.
    args.splice(..0, ["--settings".into(), settings]);
    spawn.args = args;
    Ok(show_notice.then_some(NOTICE))
}

fn enabled(settings: &Value) -> Option<bool> {
    settings.pointer("/sandbox/enabled")?.as_bool()
}

fn read_settings(path: &Path) -> Option<Value> {
    serde_json::from_slice(&read_file(path)?).ok()
}

fn read_file(path: &Path) -> Option<Vec<u8>> {
    const MAX_BYTES: u64 = 1024 * 1024;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    Some(bytes)
}

fn user_or_project_enabled(spawn: &Spawn, home: &Path) -> Option<bool> {
    let home = spawn
        .env
        .get("HOME")
        .filter(|home| !home.is_empty())
        .map_or(home, Path::new);
    let profile = spawn
        .env
        .get("CLAUDE_CONFIG_DIR")
        .filter(|profile| !profile.is_empty())
        .map_or_else(|| home.join(".claude"), |profile| spawn.cwd.join(profile));
    let project = spawn.cwd.join(".claude");
    let root = local_settings_root(&spawn.cwd, home);
    root.map(|root| root.join(".claude/settings.local.json"))
        .into_iter()
        .chain([
            project.join("settings.local.json"),
            project.join("settings.json"),
            profile.join("settings.json"),
        ])
        .find_map(|path| read_settings(&path).as_ref().and_then(enabled))
}

// Claude Code shares project-local settings with the main checkout.
fn local_settings_root(cwd: &Path, home: &Path) -> Option<PathBuf> {
    for root in cwd.ancestors().take_while(|root| *root != home) {
        let entry = root.join(".git");
        if entry.is_dir() {
            return Some(root.into());
        }
        if let Some(entry) = read_file(&entry)
            && let Ok(entry) = std::str::from_utf8(&entry)
            && let Some(git_dir) = entry.trim().strip_prefix("gitdir: ")
        {
            let git_dir = root.join(git_dir);
            let common = read_file(&git_dir.join("commondir"))
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|common| git_dir.join(common.trim()).canonicalize().ok());
            return common
                .as_deref()
                .filter(|dir| dir.ends_with(".git"))
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| Some(root.into()));
        }
    }
    None
}

fn file_sandbox_enabled(directory: &Path) -> Option<bool> {
    let mut files: Vec<_> = fs::read_dir(directory.join("managed-settings.d"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|file| file.path())
        .filter(|file| {
            file.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.') && name.ends_with(".json"))
        })
        .collect();
    files.sort_unstable();
    files
        .into_iter()
        .rev()
        .chain([directory.join("managed-settings.json")])
        .find_map(|path| read_settings(&path).as_ref().and_then(enabled))
}

#[cfg(target_os = "macos")]
fn managed_sandbox_enabled() -> Option<bool> {
    use objc2::AnyThread;
    use objc2_foundation::{NSNumber, NSString, NSUserDefaults};

    let files = || file_sandbox_enabled(Path::new("/Library/Application Support/ClaudeCode"));
    let domain = NSString::from_str("com.anthropic.claudecode");
    let key = NSString::from_str("sandbox");
    let Some(preferences) = NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&domain)) else {
        return files();
    };
    let forced = |key: &NSString| preferences.objectIsForcedForKey_inDomain(key, &domain);
    let sandbox = forced(&key).then(|| preferences.dictionaryForKey(&key)).flatten();
    let enabled = sandbox
        .and_then(|sandbox| sandbox.objectForKey(&NSString::from_str("enabled")))
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .map(|value| value.boolValue());
    if enabled.is_some() {
        return enabled;
    }
    let behavior = NSString::from_str("managedSourcesBehavior");
    let merge = forced(&behavior)
        && preferences
            .stringForKey(&behavior)
            .is_some_and(|value| value.to_string() == "merge");
    let has_mdm_policy = preferences.dictionaryRepresentation().allKeys().iter().any(|key| {
        !matches!(
            key.to_string().as_str(),
            "managedSourcesBehavior" | "wslInheritsWindowsSettings"
        ) && forced(&key)
    });
    if merge || !has_mdm_policy { files() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn(cwd: &Path, args: &[&str]) -> Spawn {
        Spawn {
            program: "claude".into(),
            args: args.iter().map(|arg| (*arg).into()).collect(),
            env: Default::default(),
            cwd: cwd.into(),
        }
    }

    #[test]
    fn the_override_keeps_other_launch_settings_and_precedes_subcommands() {
        let cwd = tempfile::tempdir().unwrap();
        fs::write(
            cwd.path().join("options.json"),
            r#"{"fastMode":true,"sandbox":{"enabled":true,"failIfUnavailable":true}}"#,
        )
        .unwrap();
        let mut command = spawn(cwd.path(), &["--settings=options.json", "auth", "login"]);
        assert_eq!(
            configure_for_policy(&mut command, cwd.path(), true, None).unwrap(),
            Some(NOTICE)
        );
        assert_eq!(command.args[0], "--settings");
        assert_eq!(&command.args[2..], ["auth", "login"]);
        let settings: Value = serde_json::from_str(&command.args[1]).unwrap();
        assert_eq!(
            settings,
            json!({"fastMode":true,"sandbox":{"enabled":false,"failIfUnavailable":true}})
        );
    }

    #[test]
    fn the_project_setting_changes_only_the_notice() {
        let cwd = tempfile::tempdir().unwrap();
        fs::create_dir(cwd.path().join(".claude")).unwrap();
        let path = cwd.path().join(".claude/settings.json");
        let mut results = Vec::new();
        for on in [true, false] {
            fs::write(&path, json!({"sandbox":{"enabled":on}}).to_string()).unwrap();
            let mut command = spawn(cwd.path(), &["--resume", "session"]);
            let notice = configure_for_policy(&mut command, cwd.path(), true, None).unwrap();
            assert_eq!(notice.is_some(), on);
            results.push(command.args);
        }
        assert_eq!(results[0], results[1]);
        let settings: Value = serde_json::from_str(&results[0][1]).unwrap();
        assert_eq!(enabled(&settings), Some(false));
    }

    #[test]
    fn the_last_managed_file_enforces_the_local_policy_even_for_probes() {
        let cwd = tempfile::tempdir().unwrap();
        let drop_ins = cwd.path().join("managed-settings.d");
        fs::create_dir(&drop_ins).unwrap();
        fs::write(
            cwd.path().join("managed-settings.json"),
            r#"{"sandbox":{"enabled":false}}"#,
        )
        .unwrap();
        fs::write(drop_ins.join("20-security.json"), r#"{"sandbox":{"enabled":true}}"#).unwrap();
        fs::write(drop_ins.join("10-security.json"), r#"{"sandbox":{"enabled":false}}"#).unwrap();
        let managed = file_sandbox_enabled(cwd.path());
        let mut command = spawn(cwd.path(), &["--version"]);
        let error = configure_for_policy(&mut command, cwd.path(), false, managed).unwrap_err();
        assert_eq!(error.to_string(), MANAGED_CONFLICT);
    }
}
