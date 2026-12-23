use std::{
    collections::BTreeSet,
    fs,
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    acp::admission::{Checks, Probe},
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
    let base = super::launch::instructions_base(instructions, &root, &spawn.cwd)?;
    let directory = tempfile::Builder::new()
        .prefix("vibe-start-")
        .tempdir_in(base)
        .map_err(|error| format!("Could not prepare Mistral Vibe's working directory: {error}"))?;
    let env = |key| {
        spawn.env.iter().find_map(|(name, value)| {
            (crate::local_provider::same_env_name(name, key) && !value.is_empty()).then_some(value)
        })
    };
    let home = env(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let home = if let Some(custom) = env("VIBE_HOME") {
        let custom = Path::new(custom);
        if let Ok(relative) = custom.strip_prefix("~") {
            home.map(|home| Path::new(home).join(relative))
        } else {
            Some(spawn.cwd.join(custom))
        }
    } else {
        home.map(|home| Path::new(home).join(".vibe"))
    };
    if let Some(home) = home.as_deref()
        && let Some((_, value)) = spawn
            .env
            .iter_mut()
            .find(|(name, value)| crate::local_provider::same_env_name(name, "VIBE_HOME") && !value.is_empty())
    {
        *value = resolved(home).to_string_lossy().into_owned();
    }
    let check = ProjectSettings {
        cwd: resolved(&spawn.cwd),
        root: resolved(&root),
        homes: home.into_iter().flat_map(|path| [resolved(&path), path]).collect(),
    };
    Ok((Box::new(check), directory))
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

pub(super) fn turned_on(root: &Path, folder: &Path) -> Option<BTreeSet<String>> {
    let cwd = folder.canonicalize().ok()?;
    let project = ProjectSettings {
        cwd: cwd.clone(),
        root: root.canonicalize().ok()?,
        homes: Vec::new(),
    };
    project
        .settings(false)
        .into_iter()
        .map(|setting| {
            let base = setting.path.ancestors().find_map(|path| {
                let parent = path.parent()?;
                (path.file_name()? == ".vibe").then_some(parent)
            })?;
            let level = cwd.strip_prefix(base).ok()?.components().count();
            let name = setting.path.strip_prefix(base).ok()?;
            let mut file = open_setting(base, name).ok()?;
            let mut digest = Sha256::new();
            let mut buffer = [0; 8192];
            loop {
                let count = file.read(&mut buffer).ok()?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            let digest = URL_SAFE_NO_PAD.encode(digest.finalize());
            Some(format!("{level} {name:?} {digest}"))
        })
        .collect()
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
        let place = Place {
            trusted: Some(true),
            root: &root,
            folder: &worktree,
            review: false,
        };
        let limited = |place: Place<'_>| place.limits_settings(|folder| turned_on(place.root, folder));
        assert!(!limited(place));
        config(&worktree, "different");
        assert!(limited(place));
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
