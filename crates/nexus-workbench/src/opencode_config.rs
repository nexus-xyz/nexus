//! OpenCode configuration files shared by app tool admission and saved-provider inspection.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Configuration search roots for the machine running OpenCode.
pub struct Roots {
    pub system: Option<PathBuf>,
    /// When set, stop the project search at this directory.
    pub project_boundary: Option<PathBuf>,
}

impl Roots {
    pub(crate) fn installed(env: &HashMap<String, String>) -> Self {
        Self {
            system: system_dir(env),
            project_boundary: None,
        }
    }
}

fn system_dir(_env: &HashMap<String, String>) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    return Some("/etc/opencode".into());
    #[cfg(target_os = "macos")]
    return Some("/Library/Application Support/opencode".into());
    #[cfg(windows)]
    return _env
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("ProgramData"))
        .map(|(_, root)| Path::new(root).join("opencode"))
        .or_else(|| Some(PathBuf::from(r"C:\ProgramData\opencode")));
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    None
}

pub(crate) struct Files {
    pub paths: Vec<PathBuf>,
    pub user_dir_known: bool,
}

pub(crate) fn files(env: &HashMap<String, String>, cwd: &Path, roots: &Roots) -> Files {
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(Path::new);
    let user = env
        .get("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|path| path.join(".config")));
    let user_dir_known = user.is_some();
    let user = user.map(|path| path.join("opencode"));
    let override_dir = env.get("OPENCODE_CONFIG_DIR").map(|dir| cwd.join(dir));
    let legacy = user.iter().chain(&override_dir).map(|dir| dir.join("config.json"));
    let mut dirs: Vec<_> = roots.system.iter().chain(&user).chain(&override_dir).cloned().collect();
    if let Some(home) = home {
        dirs.push(home.join(".opencode"));
    }
    let project_disabled = env
        .get("OPENCODE_CONFIG_PROJECT_DISABLE")
        .or_else(|| env.get(crate::claude_trust::OPENCODE_PROJECT_CONFIG_OFF))
        .is_some_and(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true"));
    if !project_disabled {
        for dir in cwd.ancestors() {
            dirs.push(dir.to_path_buf());
            dirs.push(dir.join(".opencode"));
            if roots.project_boundary.as_deref() == Some(dir) {
                break;
            }
        }
    }
    let paths = legacy
        .chain(
            dirs.into_iter()
                .flat_map(|dir| ["opencode.json", "opencode.jsonc"].map(move |file| dir.join(file))),
        )
        .chain(env.get("OPENCODE_CONFIG").map(|file| cwd.join(file)))
        .collect();
    Files { paths, user_dir_known }
}
