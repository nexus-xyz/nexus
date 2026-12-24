//! What a repository's main branch runs by itself, as its remote says it now.
//!
//! The folder's own git data is no proof: an agent, or whoever made the folder, can point `origin/main` at any commit,
//! or write one. So Nexus asks the remote itself, in a new empty folder that knows only the remote's address. It takes
//! one commit, and of its files only the agents' settings and what they name. Nothing of it runs: no hooks, no filters.
//!
//! Only an address that proves who answers counts: `https` and `ssh`. Without an answer in time, a thing counts as new.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::allowed::things_of;
use super::repository::address;
use super::things::Thing;
use crate::event::SessionAgent;
use crate::git;

/// A session's start waits this long at most.
const WAIT: Duration = Duration::from_secs(15);

/// How long the same question gets no second look: each start would wait for it again.
const AGAIN: Duration = Duration::from_secs(5 * 60);

/// The files that hold an agent's project settings, in any folder of the repository.
const SETTINGS: [&str; 7] = [
    ".claude",
    ".mcp.json",
    ".opencode",
    "opencode.json",
    "opencode.jsonc",
    ".muse",
    ".vibe",
];

/// The ids of what `agent` would run by itself in `folder` on the main branch of the repository at `root`. None: the
/// remote gave no answer, or was asked about these `new` things a moment ago.
pub(super) fn ids(
    agent: SessionAgent,
    root: &Path,
    folder: &Path,
    new: &[&Thing],
    tools: &str,
) -> Option<BTreeSet<String>> {
    let address = address(git::remotes(&git::project_top(root)?).first()?)?;
    let top = git::project_top(folder)?;
    let below = folder.strip_prefix(&top).ok()?;
    let question = new.iter().map(|thing| thing.id.as_str()).collect::<Vec<_>>().join(" ");
    if !first_in_a_while(format!("{address} {} {question}", below.display())) {
        return None;
    }
    let things = fetch(agent, &address, below, new, tools)
        .inspect_err(|error| eprintln!("nexus-workbench: the main branch of {address} was not read: {error}"))
        .ok()?;
    Some(things.into_iter().map(|thing| thing.id).collect())
}

fn first_in_a_while(question: String) -> bool {
    static ASKED: LazyLock<Mutex<BTreeMap<String, Instant>>> = LazyLock::new(Mutex::default);
    let mut asked = ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    asked.retain(|_, at| at.elapsed() < AGAIN);
    asked.insert(question, Instant::now()).is_none()
}

/// What `agent` would run by itself in the folder `below` the top of the main branch at `address`.
pub(super) fn fetch(
    agent: SessionAgent,
    address: &str,
    below: &Path,
    new: &[&Thing],
    tools: &str,
) -> Result<Vec<Thing>, String> {
    let until = Instant::now() + WAIT;
    let place = tempfile::Builder::new()
        .prefix("nexus-main-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let copy = place.path().join("copy");
    let run = |dir: &Path, args: &[&str]| {
        let env = [
            ("PATH", tools),
            ("GIT_LFS_SKIP_SMUDGE", "1"),
            ("GCM_INTERACTIVE", "never"),
            ("GIT_SSH_COMMAND", "ssh -oBatchMode=yes -oConnectTimeout=8"),
        ];
        let plain = ["-c", "core.hooksPath=/dev/null", "-c", "protocol.ext.allow=never"];
        let args: Vec<&str> = plain.iter().chain(args).copied().collect();
        let ran = git::run_until(dir, &args, &env, None, until)?;
        ran.success.then_some(()).ok_or_else(|| ran.stderr.trim().to_string())
    };
    let into = copy.to_string_lossy();
    run(
        place.path(),
        &[
            "clone",
            "--quiet",
            "--depth=1",
            "--single-branch",
            "--no-tags",
            "--filter=blob:none",
            "--no-checkout",
            "--template=",
            "--",
            address,
            &into,
        ],
    )?;
    let patterns = patterns(below, new);
    let mut sparse = vec!["sparse-checkout", "set", "--no-cone", "--"];
    sparse.extend(patterns.iter().map(String::as_str));
    run(&copy, &sparse)?;
    run(&copy, &["checkout", "--quiet"])?;
    // The same names as in the folder itself, whose path has no links.
    let copy = copy.canonicalize().map_err(|error| error.to_string())?;
    let folder = copy.join(below);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(things_of(agent, &copy, &folder))
}

/// The settings files of each folder from the top down to `below`, and the files that the `new` things name.
fn patterns(below: &Path, new: &[&Thing]) -> Vec<String> {
    let levels: Vec<PathBuf> = below.ancestors().map(Path::to_path_buf).collect();
    let names = new.iter().flat_map(|thing| &thing.names).map(String::as_str);
    let files: BTreeSet<&str> = SETTINGS.into_iter().chain(names).collect();
    levels
        .iter()
        .flat_map(|level| files.iter().map(|file| exactly(&level.join(file))))
        .collect()
}

/// A sparse-checkout pattern for one path from the top: what git reads as a pattern in it is plain text.
fn exactly(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let plain: String = path
        .chars()
        .flat_map(|c| "*?[]\\ ".contains(c).then_some('\\').into_iter().chain([c]))
        .collect();
    format!("/{plain}")
}

#[cfg(test)]
#[path = "main_branch_tests.rs"]
mod tests;
