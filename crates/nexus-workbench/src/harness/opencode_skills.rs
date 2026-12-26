//! The person's own skills in an OpenCode start that leaves the project's out.
//!
//! [`OPENCODE_EXTERNAL_SKILLS_OFF`] turns off `.claude/skills` and `.agents/skills`, the project's and the person's. The
//! start names the person's again in `skills.paths`. OpenCode looks through each folder there for `SKILL.md` files and
//! follows links. So a folder that reaches into the project, by its place or by a link, is not named as a whole: only
//! the folders in it that do not reach there are.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::opencode::edit_config;
use crate::claude_trust::{OPENCODE_EXTERNAL_SKILLS_OFF, OPENCODE_PROJECT_CONFIG_OFF};
use crate::local_provider::{jsonc, read_native_config};
use crate::opencode_config::{Roots, files};
use crate::process::Spawn;

/// How many files and folders are looked at. What is left then is not named.
const MOST: u32 = 20_000;
/// How many folders deep.
const DEEPEST: u32 = 12;

/// Names the person's own skill folders in the launch's config, for a start in `project`. OpenCode takes the last list it
/// finds and does not join them, so the folders that the person's config names are in it too. A folder that the person
/// turned off stays off. Call it before the start's own variables are set.
pub(crate) fn keep_own(spawn: &mut Spawn, project: &Path, roots: &Roots) {
    let mut env = spawn.env.clone();
    let is_off = |name: &str| {
        spawn
            .env
            .get(name)
            .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    };
    for name in [OPENCODE_PROJECT_CONFIG_OFF, "OPENCODE_CONFIG_PROJECT_DISABLE"] {
        env.insert(name.into(), "1".into());
    }
    let mut named: Vec<Value> = files(&env, &spawn.cwd, roots)
        .paths
        .iter()
        .filter_map(|file| jsonc(&read_native_config(file).ok()??))
        .filter_map(|config| config["skills"]["paths"].as_array().cloned())
        .flatten()
        .collect();
    if !is_off(OPENCODE_EXTERNAL_SKILLS_OFF) {
        if !is_off("OPENCODE_DISABLE_CLAUDE_CODE") && !is_off("OPENCODE_DISABLE_CLAUDE_CODE_SKILLS") {
            named.push(json!("~/.claude/skills"));
        }
        named.push(json!("~/.agents/skills"));
    }
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from);
    let mut look = Look::new(&[&spawn.cwd, project], home.as_deref());
    edit_config(&mut spawn.env, |config| {
        let skills = config.entry("skills").or_insert_with(|| json!({}));
        if !skills.is_object() {
            *skills = json!({});
        }
        if let Some(launch) = skills["paths"].as_array() {
            named.extend(launch.iter().cloned());
        }
        let mut paths: Vec<PathBuf> = Vec::new();
        for path in named.iter().filter_map(Value::as_str) {
            // OpenCode looks for a relative folder in the project, and fills in what is in braces.
            let folder = match (path.strip_prefix("~/"), &home) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => PathBuf::from(path),
            };
            if folder.is_absolute() && !path.contains('{') {
                look.outside(&folder, DEEPEST, &mut paths);
            }
        }
        skills["paths"] = paths.iter().filter_map(|path| path.to_str()).collect();
    });
}

struct Look {
    /// The project's folders, with no links in them.
    project: Vec<PathBuf>,
    left: u32,
    /// The folders looked through for the one in question: links can lead around in a circle.
    seen: HashSet<PathBuf>,
}

impl Look {
    fn new(folders: &[&Path], home: Option<&Path>) -> Self {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let home = home.map(real);
        let tops = folders.iter().filter_map(|folder| crate::git::project_top(folder));
        let mut project: Vec<PathBuf> = folders.iter().map(|folder| real(folder)).collect();
        project.extend(tops.map(|top| real(&top)));
        // A project that holds the home folder holds the person's own things: nothing of it is a stranger's.
        project.retain(|folder| !home.as_ref().is_some_and(|home| home.starts_with(folder)));
        Self {
            project,
            left: MOST,
            seen: HashSet::new(),
        }
    }

    /// Whether `path`, or something in it, is in the project. What cannot be read counts as that.
    fn reaches(&mut self, path: &Path, deep: u32) -> bool {
        let Some(left) = self.left.checked_sub(1) else {
            return true;
        };
        self.left = left;
        let real = match path.canonicalize() {
            Ok(real) => real,
            Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
        };
        if self.project.iter().any(|folder| real.starts_with(folder)) {
            return true;
        }
        if !real.is_dir() || !self.seen.insert(real) {
            return false;
        }
        match std::fs::read_dir(path) {
            Ok(entries) if deep > 0 => entries
                .into_iter()
                .any(|entry| entry.map_or(true, |entry| self.reaches(&entry.path(), deep - 1))),
            _ => true,
        }
    }

    /// Adds `folder` to `paths`, or the folders in it that do not reach into the project.
    fn outside(&mut self, folder: &Path, deep: u32, paths: &mut Vec<PathBuf>) {
        if !folder.is_dir() || self.left == 0 {
            return;
        }
        self.seen.clear();
        if !self.reaches(folder, deep) {
            if !paths.iter().any(|path| path == folder) {
                paths.push(folder.to_path_buf());
            }
            return;
        }
        let real = folder.canonicalize().unwrap_or_default();
        if deep == 0 || self.project.iter().any(|project| real.starts_with(project)) {
            return;
        }
        let mut inside: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            // OpenCode does not look in a hidden folder of a folder that it was given.
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .map(|entry| entry.path())
            .collect();
        inside.sort();
        for path in inside {
            self.outside(&path, deep - 1, paths);
        }
    }
}

#[cfg(test)]
#[path = "opencode_skills_tests.rs"]
mod tests;
