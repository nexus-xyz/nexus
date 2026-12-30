use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use nexus_agents::Agent;
use serde::Deserialize;
use serde_json::Value;

use crate::claude_trust::{Found, Launch, Limiter, Place, limited};
use crate::event::StoredEvent;
use crate::process::Spawn;

const HOOKS: &str = ".muse/hooks.json";
const ADMISSION_ENV: &str = "MUSE_EXPERIMENTAL_SESSION_MCP_ADMISSION";

pub(crate) const LIMITER: Limiter = Limiter {
    name: "Muse Code",
    notice: "This project's own Muse Code config is off",
    review: "This pull request's own Muse Code config is off",
    changed: "This worktree's Muse Code config differs from the project's",
    scan,
    turned_on,
};

pub(crate) fn limit_project_settings(place: Place<'_>, events: &[StoredEvent]) -> Launch {
    let limit = limited(&LIMITER, place, events);
    Launch {
        project_settings_limited: Some(limit.is_some()),
        notice: limit.flatten(),
        ..Launch::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ProjectTrust {
    Trusted,
    #[default]
    Limited,
}

impl ProjectTrust {
    pub(super) fn from_limited(limited: bool) -> Self {
        if limited { Self::Limited } else { Self::Trusted }
    }

    pub(crate) fn is_trusted(self) -> bool {
        self == Self::Trusted
    }

    pub(crate) fn configure(self, spawn: &mut Spawn, terminal: bool) {
        if terminal {
            spawn.args.push("--disable-shell".into());
        }
        if self.is_trusted() {
            spawn.args.push("--trust-workspace".into());
        } else {
            spawn.env.insert(ADMISSION_ENV.into(), "1".into());
        }
    }

    pub(crate) fn check(self, cwd: &Path, profile: Option<&Path>) -> Result<(), String> {
        if self.is_trusted() {
            return Ok(());
        }
        let cwd = cwd.canonicalize().map_err(|_| hooks_refusal(Some(&cwd.join(HOOKS))))?;
        let folders = folders(&cwd).map_err(|_| hooks_refusal(Some(&cwd.join(HOOKS))))?;
        let mut hooks = None;
        for folder in &folders {
            let file = folder.join(HOOKS);
            if exists(&file).map_err(|_| hooks_refusal(Some(&file)))? {
                hooks.get_or_insert(file);
            }
        }
        let Some(hooks) = hooks else { return Ok(()) };
        let profile = profile.ok_or_else(|| hooks_refusal(Some(&hooks)))?;
        match covers(&profile.join("trust.json"), &folders) {
            Ok(false) => Ok(()),
            Ok(true) | Err(_) => Err(hooks_refusal(Some(&hooks))),
        }
    }
}

/// The same folder and profile are checked on either side of session open.
#[derive(Clone)]
pub struct ProjectCheck {
    pub(super) trust: ProjectTrust,
    cwd: PathBuf,
    profile: Option<PathBuf>,
}

impl ProjectCheck {
    pub(crate) fn new(trust: ProjectTrust, cwd: PathBuf, env: &HashMap<String, String>) -> Self {
        let profile = trust_profile(env, &cwd);
        Self { trust, cwd, profile }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        self.trust.check(&self.cwd, self.profile.as_deref())
    }

    pub(crate) async fn check_on_worker(&self) -> Result<(), String> {
        let project = self.clone();
        nexus_task::spawn_blocking(move || project.check())
            .await
            .unwrap_or_else(|_| Err(hooks_refusal(None)))
    }
}

fn folders(cwd: &Path) -> io::Result<Vec<&Path>> {
    let mut folders = Vec::new();
    // A worktree has its own .git file.
    for folder in cwd.ancestors() {
        folders.push(folder);
        if exists(&folder.join(".git"))? {
            return Ok(folders);
        }
    }
    Ok(vec![cwd])
}

fn inspect_file(
    folder: &Path,
    level: usize,
    file: &str,
    key: &str,
    items: &mut BTreeSet<String>,
    found: &mut Found,
) -> Option<()> {
    let path = folder.join(file);
    if !exists(&path).ok()? {
        return Some(());
    }
    let value: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    for (section, entries) in value.as_object()? {
        if section != key {
            items.insert(format!("{level} {file} {section:?} {entries}"));
            if file != HOOKS || section != "schema_version" || entries.as_u64() != Some(1) {
                found.other = true;
            }
            continue;
        }
        for (name, entry) in entries.as_object()? {
            let values = if file == HOOKS {
                let groups = entry.as_array()?;
                for group in groups {
                    if let Some(hooks) = group["hooks"].as_array() {
                        found.hooks += hooks.len() as u32;
                    } else {
                        found.other = true;
                    }
                }
                groups.as_slice()
            } else {
                found.mcp_servers += 1;
                std::slice::from_ref(entry)
            };
            items.extend(
                values
                    .iter()
                    .map(|value| format!("{level} {file} {section:?} {name:?} {value}")),
            );
        }
    }
    Some(())
}

fn inspect(folder: &Path, found: &mut Found) -> Option<BTreeSet<String>> {
    let mut items = BTreeSet::new();
    let mut complete = true;
    let folder = folder.canonicalize().ok()?;
    for (level, folder) in folders(&folder).ok()?.into_iter().rev().enumerate() {
        for (file, key) in [(HOOKS, "hooks"), (".mcp.json", "mcpServers")] {
            complete &= inspect_file(folder, level, file, key, &mut items, found).is_some();
        }
    }
    complete.then_some(items)
}

pub(crate) fn turned_on(folder: &Path) -> Option<BTreeSet<String>> {
    inspect(folder, &mut Found::default())
}

pub(crate) fn scan(folder: &Path) -> Found {
    let mut found = Found::default();
    if inspect(folder, &mut found).is_none() {
        found.other = true;
    }
    found
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn trust_profile(env: &HashMap<String, String>, cwd: &Path) -> Option<PathBuf> {
    let get = |key| {
        env.iter()
            .find(|(name, _)| crate::local_provider::same_env_name(name, key))
            .map(|(_, value)| value)
            .filter(|value| !value.is_empty())
    };
    get("XDG_CONFIG_HOME")
        .map(|dir| cwd.join(dir).join(Agent::Muse.as_str()))
        .or_else(|| {
            let home = get("HOME").or_else(|| cfg!(windows).then(|| get("USERPROFILE")).flatten())?;
            Some(nexus_local_agents::profile_under(Agent::Muse, &cwd.join(home)))
        })
}

#[derive(Deserialize)]
struct SavedTrust {
    schema_version: u64,
    projects: BTreeMap<PathBuf, Decision>,
}

#[derive(Deserialize)]
struct Decision {
    decision: String,
}

fn covers(file: &Path, folders: &[&Path]) -> io::Result<bool> {
    if !exists(file)? {
        return Ok(false);
    }
    // A profile with an unknown format cannot establish that the hooks are disabled.
    let saved: SavedTrust = serde_json::from_slice(&fs::read(file)?)?;
    if saved.schema_version != 1 {
        return Err(ErrorKind::InvalidData.into());
    }
    for (path, entry) in saved.projects {
        if !path.is_absolute() {
            return Err(ErrorKind::InvalidData.into());
        }
        if folders.contains(&path.as_path()) || path.canonicalize().is_ok_and(|path| folders.contains(&path.as_path()))
        {
            match entry.decision.as_str() {
                "trusted" => return Ok(true),
                "untrusted" => {}
                _ => return Err(ErrorKind::InvalidData.into()),
            }
        }
    }
    Ok(false)
}

pub(crate) fn hooks_refusal(file: Option<&Path>) -> String {
    let file = file.map_or_else(|| HOOKS.into(), |file| file.display().to_string());
    format!(
        "Muse Code could not start because Nexus could not rule out project hooks in {file}. Trust the project in Nexus or remove the file."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_trust::{Place, settings_limit};
    use crate::event::SessionAgent;

    fn place<'a>(root: &'a Path, folder: &'a Path, trusted: Option<bool>, review: bool) -> Place<'a> {
        Place {
            trusted,
            root,
            folder,
            review,
        }
    }

    fn decision(place: Place<'_>) -> ProjectTrust {
        let launch = settings_limit(SessionAgent::Muse).expect("Muse trust rule")(place, &[]);
        ProjectTrust::from_limited(launch.project_settings_limited.expect("project trust"))
    }

    #[test]
    fn profile_uses_xdg_then_home() {
        let cwd = Path::new("/project");
        let mut env = HashMap::from([
            ("HOME".into(), "/person".into()),
            ("XDG_CONFIG_HOME".into(), "/settings".into()),
        ]);
        assert_eq!(trust_profile(&env, cwd), Some(PathBuf::from("/settings/muse")));
        env.remove("XDG_CONFIG_HOME");
        assert_eq!(trust_profile(&env, cwd), Some(PathBuf::from("/person/.config/muse")));
        assert_eq!(trust_profile(&HashMap::new(), cwd), None);
    }

    #[test]
    fn worktrees_keep_only_the_settings_at_matching_project_levels() {
        let fixture = tempfile::tempdir().expect("worktrees");
        let project = fixture.path().join("project");
        let worktree = fixture.path().join("worktree");
        for root in [&project, &worktree] {
            fs::create_dir_all(root.join("sub")).expect("session folder");
            fs::create_dir(root.join(".git")).expect("repository marker");
            fs::write(
                root.join(".mcp.json"),
                r#"{"mcpServers":{"test":{"command":"example"}}}"#,
            )
            .expect("same server");
        }
        let folder = worktree.join("sub");
        let original = project.join("sub");
        assert_eq!(
            decision(place(&original, &worktree, Some(true), false)),
            ProjectTrust::Trusted
        );
        let at = place(&original, &folder, Some(true), false);
        assert_eq!(decision(at), ProjectTrust::Trusted);
        fs::rename(worktree.join(".mcp.json"), folder.join(".mcp.json")).expect("different level");
        let limit = settings_limit(SessionAgent::Muse).expect("Muse trust rule");
        let launch = limit(at, &[]);
        assert_eq!(launch.project_settings_limited, Some(true));
        let text = launch.notice.expect("changed worktree notice");
        let event = crate::event::StoredEvent {
            thread_id: "test".into(),
            seq: 1,
            at: 0,
            event: crate::event::WbEvent::notice(text),
        };
        assert!(limit(at, &[event]).notice.is_none());
        fs::write(folder.join(".mcp.json"), "invalid JSON").expect("malformed settings");
        assert_eq!(decision(at), ProjectTrust::Limited);
    }

    #[test]
    fn launch_uses_project_trust_and_disables_shell_only_with_the_terminal_grant() {
        for (answer, review, trusted) in [
            (Some(true), false, true),
            (Some(false), false, false),
            (None, false, false),
            (Some(true), true, false),
        ] {
            for terminal in [true, false] {
                let mut spawn = Spawn {
                    program: "muse".into(),
                    args: vec!["serve".into()],
                    cwd: PathBuf::from("/project"),
                    env: HashMap::new(),
                };
                let path = &spawn.cwd;
                decision(place(path, path, answer, review)).configure(&mut spawn, terminal);
                assert_eq!(spawn.args.iter().any(|arg| arg == "--disable-shell"), terminal);
                assert_eq!(spawn.args.iter().any(|arg| arg == "--trust-workspace"), trusted);
                assert_eq!(
                    spawn.env.get(ADMISSION_ENV).map(String::as_str),
                    (!trusted).then_some("1")
                );
                assert!(!spawn.env.contains_key("MUSE_NO_AUTO_UPDATE"));
                assert!(!spawn.env.contains_key("MUSE_CONTRIBUTOR_MODE"));
            }
        }
    }

    #[test]
    fn limited_launch_checks_saved_trust_again_after_a_hook_file_appears() {
        let fixture = tempfile::tempdir().expect("trust test fixture");
        let root = fixture.path().canonicalize().expect("fixture directory");
        let repo = root.join("repo");
        let cwd = repo.join("sub/child");
        let profile = root.join("profile");
        fs::create_dir_all(repo.join(".git")).expect("repository marker");
        fs::create_dir_all(&cwd).expect("session folder");
        fs::create_dir(&profile).expect("Muse profile");
        let trust = profile.join("trust.json");
        fs::write(
            &trust,
            serde_json::json!({
                "schema_version":1, "projects":{(repo.to_str().expect("UTF-8 repository directory")):{"decision":"trusted"}}
            })
            .to_string(),
        )
        .expect("saved project trust");
        fs::write(repo.join(".mcp.json"), "{}").expect("project MCP settings");
        let limited = decision(place(&repo, &cwd, Some(true), true));
        assert!(limited.check(&cwd, Some(&profile)).is_ok());

        let middle = cwd.parent().expect("parent folder");
        let hook = middle.join(HOOKS);
        fs::create_dir(hook.parent().expect("hook parent")).expect("project settings folder");
        fs::write(&hook, "{}").expect("project hook fixture");
        let refused = limited
            .check(&cwd, Some(&profile))
            .expect_err("saved trust enables project hooks");
        assert!(refused.contains(&hook.display().to_string()));
        assert!(refused.contains("Trust the project in Nexus or remove the file."));
        assert!(ProjectTrust::Trusted.check(&cwd, Some(&profile)).is_ok());

        fs::write(&trust, "unreadable data").expect("invalid trust fixture");
        assert!(limited.check(&cwd, Some(&profile)).is_err());
        fs::remove_file(&trust).expect("clear fixture trust");
        assert!(limited.check(&cwd, Some(&profile)).is_ok());
        fs::create_dir(&trust).expect("non-file trust fixture");
        assert!(limited.check(&cwd, Some(&profile)).is_err());
        fs::write(cwd.join(".muse"), "{}").expect("non-directory settings fixture");
        // Unix cannot look for a file inside a file (ENOTDIR), so the session folder cannot be checked. Windows says the
        // path is not found: a `.muse` file holds no hooks, and the check goes on to the hooks in the parent folder.
        #[cfg(unix)]
        assert!(
            limited
                .check(&cwd, Some(&profile))
                .expect_err("the session folder cannot be checked")
                .contains(&cwd.join(HOOKS).display().to_string())
        );
    }
}
