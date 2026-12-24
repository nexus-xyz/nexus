use std::{
    fs,
    io::{self, ErrorKind, Read},
    path::{Component, Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
    acp::admission::{Checks, Probe},
    claude_trust::things::{Kind, Source, Thing, file_name},
    process::Spawn,
};

const CONFIG: &str = "config.toml";
const HOOKS: &str = "hooks.toml";
const DIRECTORIES: [&str; 3] = ["agents", "plugins", "tools"];

struct ProjectSettings {
    cwd: PathBuf,
    root: PathBuf,
    homes: Vec<PathBuf>,
}

struct Setting {
    path: PathBuf,
    scope: Option<PathBuf>,
}

impl Setting {
    fn probe(&self) -> Option<Probe> {
        Some(Probe {
            method: "_trust/status",
            params: json!({ "cwd": self.scope.as_ref()?.to_str()? }),
        })
    }

    fn refusal(&self) -> String {
        let file = self.path.display();
        format!(
            "Mistral Vibe could not start because Nexus could not rule out project settings in {file}. Trust the project in Nexus or remove the file."
        )
    }
}

pub(super) fn check(
    root: PathBuf,
    spawn: &mut Spawn,
    instructions: Option<&Path>,
) -> Result<(Box<dyn Checks>, tempfile::TempDir), String> {
    let env = |name| {
        spawn.env.iter().find_map(|(key, value)| {
            (crate::local_provider::same_env_name(key, name) && !value.is_empty()).then_some(value)
        })
    };
    let account_home = std::env::home_dir();
    let home = env(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|home| spawn.cwd.join(home))
        .or_else(|| account_home.clone());
    let custom = env("VIBE_HOME").map(Path::new);
    let configured = match custom {
        Some(custom) if custom.starts_with("~") => home
            .as_ref()
            .map(|home| home.join(custom.strip_prefix("~").unwrap_or(custom))),
        Some(custom) if custom.as_os_str().as_encoded_bytes().starts_with(b"~") => None,
        Some(custom) => Some(spawn.cwd.join(custom)),
        None => home.map(|home| home.join(".vibe")),
    };
    let resolved_home = configured
        .as_deref()
        .map(resolve_home)
        .transpose()
        .map_err(|_| home_refusal(configured.as_deref().unwrap_or(Path::new("VIBE_HOME"))))?;
    if let Some(custom) = custom
        && resolved_home.is_none()
    {
        return Err(home_refusal(custom));
    }
    let cwd = resolved(&spawn.cwd);
    let root = resolved(&root);
    if let Some(profile) = &resolved_home {
        if profile_inside_project(profile, &root, &cwd, account_home.as_deref()) {
            return Err(format!(
                "Mistral Vibe could not start because its home folder {} is inside the project. Set VIBE_HOME to a folder outside the project or trust the project in Nexus.",
                profile.display()
            ));
        }
        if custom.is_some()
            && let Some((_, value)) = spawn
                .env
                .iter_mut()
                .find(|(name, value)| crate::local_provider::same_env_name(name, "VIBE_HOME") && !value.is_empty())
        {
            *value = profile.to_str().ok_or_else(|| home_refusal(profile))?.to_owned();
        }
    }

    let base = super::launch::instructions_base(instructions, &root, &cwd)?;
    let directory = tempfile::Builder::new()
        .prefix("vibe-start-")
        .tempdir_in(base)
        .map_err(|error| format!("Could not prepare Mistral Vibe's working directory: {error}"))?;
    let check = ProjectSettings {
        cwd,
        root,
        homes: resolved_home.into_iter().chain(configured).collect(),
    };
    Ok((Box::new(check), directory))
}

fn home_refusal(path: &Path) -> String {
    format!(
        "Mistral Vibe could not resolve its home folder {}. Set VIBE_HOME to an absolute folder outside the project.",
        path.display()
    )
}

fn profile_inside_project(profile: &Path, root: &Path, cwd: &Path, account_home: Option<&Path>) -> bool {
    if !profile.starts_with(root) && !profile.starts_with(cwd) {
        return false;
    }
    let Some(account_home) = account_home.map(resolved) else {
        return true;
    };
    let default = account_home.join(".vibe");
    let ordinary_home = resolve_home(&default).is_ok_and(|home| home == profile)
        && (root == account_home || cwd == account_home)
        && (cwd == account_home || !profile.starts_with(cwd));
    !ordinary_home
}

fn resolve_home(path: &Path) -> io::Result<PathBuf> {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            Component::Normal(_) => {
                result.push(part);
                match result.canonicalize() {
                    Ok(existing) => result = existing,
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        if result.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
                            return Err(error);
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            _ => result.push(part),
        }
    }
    Ok(result)
}

impl Checks for ProjectSettings {
    fn probes(&self) -> Vec<Probe> {
        let mut probes = Vec::new();
        for probe in self.settings(true).iter().filter_map(Setting::probe) {
            if !probes.contains(&probe) {
                probes.push(probe);
            }
        }
        probes
    }

    fn admit(&self, replies: &[(Probe, Value)]) -> Result<(), String> {
        for setting in self.settings(true) {
            if !setting.probe().is_some_and(|probe| {
                replies
                    .iter()
                    .any(|(sent, reply)| sent == &probe && reply["trust_status"] == "untrusted")
            }) {
                return Err(setting.refusal());
            }
        }
        Ok(())
    }
}

impl ProjectSettings {
    fn folders(&self) -> impl Iterator<Item = &Path> {
        let inside = |folder: &Path| self.cwd.starts_with(folder);
        let boundary = [
            repository(&self.cwd),
            repository(&self.root).filter(|repo| inside(repo)),
            Some(self.root.as_path()).filter(|root| inside(root)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|path| path.components().count())
        .unwrap_or(&self.cwd);
        self.cwd
            .ancestors()
            .take_while(move |folder| folder.starts_with(boundary))
    }

    fn settings(&self, first_in_folder: bool) -> Vec<Setting> {
        let mut settings = Vec::new();
        for config in self.configs() {
            let selected = matches!(entry(&config.path), Some(Entry::File));
            settings.push(config);
            if first_in_folder && selected {
                break;
            }
        }
        let directory = self.cwd.join(".vibe");
        if self.is_home(&self.cwd) || self.is_home(&directory) {
            return settings;
        }
        if matches!(entry(&directory), Some(Entry::Directory)) {
            let mut files = Vec::new();
            if let Some(hooks) = file(&directory.join(HOOKS)) {
                files.push(hooks);
            }
            for name in DIRECTORIES {
                if first_in_folder && !files.is_empty() {
                    break;
                }
                collect_files(directory.join(name), name == "agents", first_in_folder, &mut files);
            }
            settings.extend(files.into_iter().map(|path| Setting {
                path,
                scope: Some(self.cwd.clone()),
            }));
        }
        settings
    }

    fn is_home(&self, path: &Path) -> bool {
        self.homes.iter().any(|home| path == home)
    }

    fn configs(&self) -> impl Iterator<Item = Setting> + '_ {
        self.folders()
            .take_while(|folder| !self.homes.iter().any(|home| home.parent() == Some(folder)))
            .filter_map(|folder| {
                let directory = folder.join(".vibe");
                if self.is_home(folder) || self.is_home(&directory) {
                    return None;
                }
                match entry(&directory) {
                    Some(Entry::Directory) => Some(Setting {
                        path: file(&directory.join(CONFIG))?,
                        scope: Some(directory),
                    }),
                    Some(Entry::Unknown) => Some(Setting {
                        path: directory,
                        scope: None,
                    }),
                    Some(Entry::File) | None => None,
                }
            })
    }
}

#[derive(Clone, Copy)]
enum Entry {
    Directory,
    File,
    Unknown,
}

fn entry(path: &Path) -> Option<Entry> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Some(Entry::Directory),
        Ok(meta) if meta.is_file() => Some(Entry::File),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        _ => Some(Entry::Unknown),
    }
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn repository(path: &Path) -> Option<&Path> {
    path.ancestors().find(|folder| entry(&folder.join(".git")).is_some())
}

fn file(path: &Path) -> Option<PathBuf> {
    match entry(path)? {
        Entry::Directory if fs::read_dir(path).is_ok() => None,
        _ => Some(path.to_path_buf()),
    }
}

fn collect_files(root: PathBuf, agent_profiles: bool, first: bool, files: &mut Vec<PathBuf>) {
    let mut pending = vec![root.clone()];
    while let Some(path) = pending.pop() {
        match entry(&path) {
            None => continue,
            Some(Entry::Directory) => {
                if agent_profiles && path != root {
                    continue;
                }
                if let Ok(mut children) = fs::read_dir(&path).and_then(|entries| {
                    entries
                        .map(|child| child.map(|child| child.path()))
                        .collect::<std::io::Result<Vec<_>>>()
                }) {
                    children.sort_unstable();
                    pending.extend(children.into_iter().rev());
                    continue;
                }
            }
            Some(Entry::File) if agent_profiles && path.extension().is_none_or(|ext| ext != "toml") => continue,
            Some(Entry::File | Entry::Unknown) => {}
        }
        files.push(path);
        if first {
            return;
        }
    }
}

/// Everything that Mistral Vibe would run by itself for a session in `folder` of the project at `root`: each settings
/// file as a whole, as Nexus does not read its format.
pub(crate) fn things(root: &Path, folder: &Path) -> Vec<Thing> {
    let cwd = resolved(folder);
    let project = ProjectSettings {
        cwd: cwd.clone(),
        root: resolved(root),
        homes: Vec::new(),
    };
    let settings = project.settings(false);
    settings.iter().map(|setting| thing(&cwd, &setting.path)).collect()
}

fn thing(cwd: &Path, path: &Path) -> Thing {
    let source = |folder| Source {
        file: file_name(path, cwd),
        folder,
    };
    let read = || {
        let base = path.ancestors().find_map(|path| {
            let parent = path.parent()?;
            (path.file_name()? == ".vibe").then_some(parent)
        })?;
        // Where it is counts too: a closer folder's file wins over an outer one's.
        let level = cwd.strip_prefix(base).ok()?.components().count();
        let name = path.strip_prefix(base).ok()?;
        let mut bytes = format!("{level} {name:?} ").into_bytes();
        let start = bytes.len();
        open_setting(base, name).ok()?.read_to_end(&mut bytes).ok()?;
        let says = String::from_utf8_lossy(bytes.get(start..)?).into_owned();
        let part = |text| name.iter().any(|part| part == text);
        let kind = match () {
            () if part(HOOKS) => Kind::Hook,
            () if part("plugins") || part("tools") => Kind::Plugin,
            () => Kind::Setting,
        };
        // The person reads the whole file, as nothing here can say which line of it runs.
        Some(source(base).whole(kind, &says, &bytes))
    };
    read().unwrap_or_else(|| source(cwd).unread())
}

#[cfg(unix)]
fn open_setting(base: &Path, file: &Path) -> io::Result<fs::File> {
    use nix::{
        fcntl::{OFlag, open, openat},
        sys::stat::Mode,
    };

    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let mut directory = open(base, flags | OFlag::O_DIRECTORY, Mode::empty())?;
    let mut components = file.iter().peekable();
    while let Some(part) = components.next() {
        if components.peek().is_some() {
            directory = openat(&directory, part, flags | OFlag::O_DIRECTORY, Mode::empty())?;
        } else {
            let file = fs::File::from(openat(&directory, part, flags, Mode::empty())?);
            if file.metadata()?.is_file() {
                return Ok(file);
            }
        }
    }
    Err(ErrorKind::InvalidData.into())
}

#[cfg(not(unix))]
fn open_setting(base: &Path, file: &Path) -> io::Result<fs::File> {
    let path = base.join(file);
    if !matches!(entry(&path), Some(Entry::File)) || path.canonicalize()? != path {
        return Err(ErrorKind::InvalidData.into());
    }
    fs::File::open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude_trust::Place;

    fn config(root: &Path, model: &str) -> PathBuf {
        let path = root.join(".vibe").join(CONFIG);
        fs::create_dir_all(path.parent().expect("fixture parent")).expect("fixture directory");
        fs::write(&path, format!("active_model = {model:?}\n")).expect("fixture settings");
        path
    }

    #[test]
    fn opening_uses_only_settings_within_the_project() {
        let temp = tempfile::tempdir().expect("fixture");
        let outer = temp.path().canonicalize().expect("fixture path");
        let root = outer.join("repo");
        let cwd = root.join("worktree");
        fs::create_dir_all(root.join(".git")).expect("repository");
        fs::create_dir_all(&cwd).expect("worktree");
        fs::write(cwd.join(".git"), "gitdir: example").expect("worktree marker");

        config(&outer, "parent");
        let mut project = ProjectSettings {
            cwd,
            root: root.clone(),
            homes: Vec::new(),
        };
        assert!(project.admit(&[]).is_ok());
        let file = config(&root, "project");
        let refusal = project.admit(&[]).expect_err("settings in the project");
        assert!(refusal.contains(&file.display().to_string()));

        project.homes.push(root.join(".vibe"));
        assert!(project.admit(&[]).is_ok());
    }

    #[test]
    fn a_worktree_keeps_its_existing_project_settings() {
        let temp = tempfile::tempdir().expect("fixture");
        let root = temp.path().join("repo");
        let worktree = temp.path().join("worktree");
        for folder in [&root, &worktree] {
            fs::create_dir_all(folder.join(".git")).expect("repository");
            config(folder, "original");
        }
        let answers = crate::claude_trust::allowed::of_folder(crate::event::SessionAgent::Vibe, &root);
        let place = Place {
            trusted: Some(true),
            root: &root,
            folder: &worktree,
            review: false,
            answers: &answers,
            kept: Path::new("unused"),
        };
        assert!(!place.limits_settings(&things(&root, &worktree)));
        config(&worktree, "different");
        assert!(
            things(&root, &worktree)[0].text.contains("different"),
            "the person reads what the file says"
        );
        assert!(place.limits_settings(&things(&root, &worktree)));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_reported_at_its_project_path() {
        let temp = tempfile::tempdir().expect("fixture");
        let outer = temp.path().canonicalize().expect("fixture path");
        let cwd = outer.join("repo");
        let file = config(&cwd, "project");
        fs::remove_file(&file).expect("remove fixture");
        std::os::unix::fs::symlink(outer.join("outside"), &file).expect("link fixture");
        let project = ProjectSettings {
            cwd: cwd.clone(),
            root: cwd,
            homes: Vec::new(),
        };
        let refusal = project.admit(&[]).expect_err("settings link");
        assert!(refusal.contains(&file.display().to_string()));
    }
}

#[cfg(test)]
mod profiles {
    use super::*;

    fn limited_profile(root: &Path, profile: &Path, startup: &Path) -> String {
        let mut spawn = Spawn {
            program: "unused".into(),
            args: Vec::new(),
            cwd: root.to_path_buf(),
            env: [("VIBE_HOME".to_owned(), profile.to_string_lossy().into_owned())].into(),
        };
        let Err(refusal) = check(root.to_path_buf(), &mut spawn, Some(startup)) else {
            panic!("profile inside the project passed startup");
        };
        assert!(!startup.exists(), "refusal must precede process preparation");
        refusal
    }

    #[test]
    fn a_relative_profile_inside_the_project_refuses_before_preparation() {
        let temp = tempfile::tempdir().expect("fixture");
        let root = temp.path().canonicalize().expect("fixture path");
        let project = root.join("repo");
        fs::create_dir(&project).expect("fixture project");
        let refusal = limited_profile(&project, Path::new(".vibe"), &root.join("startup"));
        assert!(refusal.contains(&project.join(".vibe").display().to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn an_outside_profile_alias_into_the_project_refuses_before_preparation() {
        let temp = tempfile::tempdir().expect("fixture");
        let root = temp.path().canonicalize().expect("fixture path");
        let project = root.join("repo");
        let profile = project.join("profile");
        fs::create_dir_all(&profile).expect("fixture profile");
        let alias = root.join("alias");
        std::os::unix::fs::symlink(&profile, &alias).expect("fixture alias");
        let refusal = limited_profile(&project, &alias, &root.join("startup"));
        assert!(refusal.contains(&profile.display().to_string()));
    }

    #[test]
    fn the_account_profile_is_allowed_when_the_project_is_the_home_folder() {
        let temp = tempfile::tempdir().expect("fixture");
        let home = temp.path().canonicalize().expect("fixture home");
        let profile = home.join(".vibe");
        fs::create_dir(&profile).expect("fixture profile");
        fs::write(profile.join(CONFIG), "active_model = 'test'\n").expect("fixture settings");
        assert!(!profile_inside_project(&profile, &home, &home, Some(&home)));
        let check = ProjectSettings {
            cwd: home.clone(),
            root: home,
            homes: vec![profile],
        };
        assert!(check.admit(&[]).is_ok());
    }
}
