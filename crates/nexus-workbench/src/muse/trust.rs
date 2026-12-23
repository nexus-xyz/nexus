use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use nexus_agents::Agent;
use serde::Deserialize;

use crate::claude_trust::Place;
use crate::process::Spawn;

const HOOKS: &str = ".muse/hooks.json";
const ADMISSION_ENV: &str = "MUSE_EXPERIMENTAL_SESSION_MCP_ADMISSION";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ProjectTrust {
    Trusted,
    #[default]
    Limited,
}

impl ProjectTrust {
    pub(crate) fn for_project(place: Place<'_>) -> Self {
        if place.trusted == Some(true) && !place.review {
            Self::Trusted
        } else {
            Self::Limited
        }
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
        let mut folders = vec![cwd.as_path()];
        // A worktree has its own .git file. Saved trust for another checkout does not follow it.
        for folder in cwd.ancestors() {
            let git = folder.join(".git");
            if exists(&git).map_err(|_| hooks_refusal(Some(&folder.join(HOOKS))))? {
                folders = cwd.ancestors().take_while(|dir| *dir != folder).collect();
                folders.push(folder);
                break;
            }
        }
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

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn trust_profile(env: &HashMap<String, String>, cwd: &Path) -> Option<PathBuf> {
    let get = |key| env.get(key).filter(|value| !value.is_empty());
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

    fn place<'a>(root: &'a Path, folder: &'a Path, trusted: Option<bool>, review: bool) -> Place<'a> {
        Place {
            trusted,
            root,
            folder,
            review,
        }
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
                ProjectTrust::for_project(place(path, path, answer, review)).configure(&mut spawn, terminal);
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
        let limited = ProjectTrust::for_project(place(&repo, &cwd, Some(true), true));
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
        assert!(
            limited
                .check(&cwd, Some(&profile))
                .expect_err("the session folder cannot be checked")
                .contains(&cwd.join(HOOKS).display().to_string())
        );
    }
}
