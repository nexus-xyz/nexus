//! A machine whose disk is a copy of the project ([`super::project_copy`]) starts from it: each repository is brought to
//! the newest commit of its branch, and what the setup made is there already.
//!
//! The setup runs again only when what it works from changed since the copy was made: the project's script, or a file
//! that says what to install ([`is_input`]). What it made then goes away first, because a run never replaces what a
//! repository holds. The packages it fetched stay in its own home folder, so that run is short.
//!
//! The copy is taken once, and whole. When any part of it does not fit this machine's project, or a repository cannot
//! be brought up to date, all of it is removed and the machine starts as one with no copy.

use std::path::{Component, Path, PathBuf};

use super::project_copy::{Copied, Copy, MARKER, VERSION};
use super::{RepoView, Setup, SiblingAuth, inside_home};
use crate::clone::{self, Checkout, GithubAuth, Progress};
use crate::git;

/// Under the home folder: what an earlier setup made, on its way out.
const GOING: &str = ".nexus/warm/going";

/// The project's clones, taken from the copy.
pub(super) struct Taken {
    /// The primary's folder.
    pub(super) dest: PathBuf,
    /// Whether the setup must run again.
    pub(super) stale: bool,
}

/// One repository of this machine's project.
struct Wanted<'a> {
    repo: &'a str,
    checkout: Checkout,
    auth: Auth<'a>,
    copied: Copied,
}

enum Auth<'a> {
    Primary(&'a GithubAuth),
    Ask(&'a SiblingAuth),
}

/// Brings one repository of the copy, in its folder, to the newest commit of its branch.
pub(super) type Refresh<'a> = &'a (dyn Fn(&str, &Checkout, &Path, &GithubAuth) -> Result<(), String> + Sync);

/// Takes the copy on this disk for `repo` and `siblings`. None when there is none that fits: nothing of it is left
/// then.
pub(super) fn take(
    setup: &Setup,
    repo: &str,
    siblings: &[SiblingAuth],
    home: &Path,
    auth: Option<&GithubAuth>,
    refresh: Refresh,
) -> Option<Taken> {
    let marker = home.join(MARKER);
    let text = std::fs::read_to_string(&marker).ok()?;
    let copy: Option<Copy> = serde_json::from_str(&text).ok();
    setup.progress(Progress::stage("Starting from the project's saved copy"));
    let root = |folder: &Option<String>| match folder {
        Some(folder) => home.join(folder),
        None => home.to_path_buf(),
    };
    let taken = match &copy {
        Some(copy) => bring_up(setup, copy, &root(&copy.folder), repo, siblings, home, auth, refresh),
        None => Err("what it holds cannot be read".into()),
    };
    // Last: a host that stops before this has the folders in its saved state, removes them, and starts again.
    let _ = std::fs::remove_file(&marker);
    match taken {
        Ok(taken) => Some(taken),
        Err(why) => {
            eprintln!("nexus-workbench: setup: the project's saved copy is not used: {why}");
            if let Some(copy) = &copy {
                for repo in &copy.repositories {
                    let folder = root(&copy.folder).join(&repo.folder);
                    if inside_home(&folder, home) {
                        clone::remove_clone(&folder);
                    }
                }
            }
            setup.clear_siblings();
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn bring_up(
    setup: &Setup,
    copy: &Copy,
    root: &Path,
    repo: &str,
    siblings: &[SiblingAuth],
    home: &Path,
    auth: Option<&GithubAuth>,
    refresh: Refresh,
) -> Result<Taken, String> {
    if copy.version != VERSION {
        return Err(format!("its form is {}", copy.version));
    }
    if setup.project_root(home).unwrap_or_else(|| home.to_path_buf()) != root {
        return Err("the project's folder changed".into());
    }
    let auth = auth.ok_or("no access to the first repository")?;
    // Its setup ran as the first one's.
    if !copy
        .repositories
        .first()
        .is_some_and(|first| first.repo.eq_ignore_ascii_case(repo))
    {
        return Err("the project's first repository changed".into());
    }
    let of = |repo: &str, checkout: &Checkout| {
        let folder = RepoView::of(repo, checkout).folder;
        copy.repositories
            .iter()
            .find(|copied| copied.repo.eq_ignore_ascii_case(repo) && copied.folder == folder)
            .cloned()
            .ok_or("the project's repositories changed")
    };
    let mut wanted = vec![Wanted {
        repo,
        copied: of(repo, &setup.checkout())?,
        checkout: setup.checkout(),
        auth: Auth::Primary(auth),
    }];
    for sibling in siblings {
        wanted.push(Wanted {
            repo: &sibling.repo,
            copied: of(&sibling.repo, &sibling.checkout)?,
            checkout: sibling.checkout.clone(),
            auth: Auth::Ask(sibling),
        });
    }
    if wanted.len() != copy.repositories.len() {
        return Err("the project's repositories changed".into());
    }
    // Saved before git touches anything, as a clone's folder is.
    let dest = root.join(&wanted[0].copied.folder);
    setup.cloning_at(&dest);
    for each in &wanted[1..] {
        setup.sibling_at(&root.join(&each.copied.folder));
    }
    let changed = std::thread::scope(|scope| {
        let runs: Vec<_> = wanted
            .iter()
            .map(|each| scope.spawn(move || newest(each, &root.join(&each.copied.folder), refresh)))
            .collect();
        runs.into_iter()
            .map(|run| run.join().unwrap_or_else(|_| Err("it stopped".into())))
            .collect::<Result<Vec<_>, String>>()
    })?;
    for each in &wanted {
        setup.cloned_into(&root.join(&each.copied.folder), each.repo);
    }
    let script = setup.script();
    let runs = script.as_deref().unwrap_or(crate::default_setup::SCRIPT);
    let stale = copy.script != script || changed.iter().flatten().any(|path| is_input(path, runs));
    if stale {
        for each in &wanted {
            clear_made(&root.join(&each.copied.folder), &each.copied.made, home)?;
        }
    } else {
        setup.set_changes(copy.changes.clone());
    }
    Ok(Taken { dest, stale })
}

/// Brings the repository up to date. The files that differ from the copy's commit.
fn newest(wanted: &Wanted, dest: &Path, refresh: Refresh) -> Result<Vec<String>, String> {
    let head = || git::head_commit(dest).ok_or("a repository of it cannot be read".to_string());
    if head()? != wanted.copied.commit {
        return Err("a repository of it is at another commit than it says".into());
    }
    let asked;
    let auth = match &wanted.auth {
        Auth::Primary(auth) => *auth,
        Auth::Ask(sibling) => {
            asked = (sibling.auth)()?;
            &asked
        }
    };
    refresh(wanted.repo, &wanted.checkout, dest, auth)?;
    let now = head()?;
    if now == wanted.copied.commit {
        return Ok(Vec::new());
    }
    // Renames are not looked for: that would fetch both files.
    let args = ["diff", "--name-only", "--no-renames", "-z", &wanted.copied.commit, &now];
    let changed = git::git_untrimmed(dest, &args, &[])?;
    Ok(changed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(String::from)
        .collect())
}

/// The files that say what a project's setup installs, by name, in any folder.
const INPUTS: &[&str] = &[
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    ".npmrc",
    ".yarnrc.yml",
    "deno.lock",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    "go.mod",
    "go.sum",
    "go.work",
    "pyproject.toml",
    "uv.lock",
    "poetry.lock",
    "Pipfile",
    "Pipfile.lock",
    "setup.py",
    "setup.cfg",
    "environment.yml",
    "Gemfile",
    "Gemfile.lock",
    "composer.json",
    "composer.lock",
    "mix.exs",
    "mix.lock",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "gradle.lockfile",
    "libs.versions.toml",
    "flake.nix",
    "flake.lock",
    ".gitmodules",
    ".nvmrc",
    ".node-version",
    ".python-version",
    ".ruby-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    "Makefile",
    "justfile",
    "Justfile",
];

/// Whether a setup that runs `script` may do something else after `path` changed: it is one of [`INPUTS`], a list of
/// Python packages, or the script names it.
pub(super) fn is_input(path: &str, script: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    INPUTS.contains(&name)
        || (name.starts_with("requirements") && (name.ends_with(".txt") || name.ends_with(".in")))
        || script.contains(name)
}

/// Takes what the copy's setup made out of `dest`. It is moved away now and deleted later: a big folder takes a while.
fn clear_made(dest: &Path, made: &[String], home: &Path) -> Result<(), String> {
    let going = home.join(GOING);
    let failed = |error: std::io::Error| format!("what its setup made could not be removed: {error}");
    std::fs::create_dir_all(&going).map_err(failed)?;
    let into = tempfile::Builder::new().tempdir_in(&going).map_err(failed)?.keep();
    let real = dest.canonicalize().map_err(failed)?;
    for (at, name) in made.iter().enumerate() {
        let relative = Path::new(name.trim_end_matches('/'));
        let plain = relative.components().all(|part| matches!(part, Component::Normal(_)));
        let path = dest.join(relative);
        // Never through a link: the newest commit may have put one there.
        let inside = path.parent().and_then(|parent| parent.canonicalize().ok());
        if name.is_empty() || !plain || !inside.is_some_and(|parent| parent.starts_with(&real)) {
            continue;
        }
        // A file that the newest commit tracks at that name is the repository's now.
        let tracked = git::git_untrimmed(dest, &["ls-files", "-z", "--", name], &[])?;
        if !tracked.is_empty() {
            continue;
        }
        match std::fs::rename(&path, into.join(at.to_string())) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(failed(error)),
            _ => {}
        }
    }
    std::thread::spawn(move || {
        let _ = std::fs::remove_dir_all(into);
    });
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "from_copy_tests.rs"]
mod tests;
