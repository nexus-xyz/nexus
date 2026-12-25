//! What a repository's main branch has, as its remote says it now: what it runs by itself, and whether a folder is a
//! copy of it.
//!
//! The folder's own git data is no proof: an agent, or whoever made the folder, can point `origin/main` at any commit,
//! or write one. So Nexus asks the remote itself, in a new empty folder that knows only the remote's address. It takes
//! one commit, and of its files only what it needs. Nothing of it runs: no hooks, no filters.
//!
//! Only an address that proves who answers counts: `https` and `ssh`. Without an answer in time, a thing counts as new.
//!
//! Nothing that an agent can write decides here. The new folder is in `~/.nexus`, which the agents' sandbox closes
//! ([`copies`]). git reads none of the person's settings, which an agent may write: of those it gets the names of the
//! known sign-in helpers only ([`settings`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use super::allowed::things_of;
use super::repository::address;
use super::things::Thing;
use crate::event::SessionAgent;
use crate::git;

/// A session's start waits this long at most.
const WAIT: Duration = Duration::from_secs(15);

/// How long a look at a whole folder may take. Nothing waits for it.
const COMPARE: Duration = Duration::from_secs(90);

/// How long the same question gets no second look: each start would wait for it again.
const AGAIN: Duration = Duration::from_secs(5 * 60);

/// A copy that is older than this was left behind by a Nexus that stopped.
const OLD: Duration = Duration::from_secs(60 * 60);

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

/// The names of what an agent reads by itself, or that says which files git leaves out, in lower case. The starts of names.
const READ: [&str; 15] = [
    ".agents",
    ".claude",
    ".codex",
    ".cursor",
    ".gitattributes",
    ".gitignore",
    ".mcp.json",
    ".muse",
    ".opencode",
    ".vibe",
    "agents.",
    "claude.",
    "context.md",
    "gemini.",
    "opencode.",
];

/// Where the copies go, for the home folder `home`.
pub fn copies(home: &Path) -> PathBuf {
    home.join(".nexus").join("main-branch")
}

fn own_copies() -> Option<PathBuf> {
    // A test must not write in the person's home.
    match cfg!(test) {
        true => None,
        false => std::env::home_dir().map(|home| copies(&home)),
    }
}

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
    let things = Copy::of(&address, &own_copies()?, tools, WAIT)
        .and_then(|copy| copy.things(agent, below, new))
        .inspect_err(|error| eprintln!("nexus-workbench: the main branch of {address} was not read: {error}"))
        .ok()?;
    Some(things.into_iter().map(|thing| thing.id).collect())
}

/// Whether the checkout at `top` is its remote's main branch, file by file. False also when the remote gave no answer,
/// or was asked a moment ago.
pub(super) fn is_copy(top: &Path, tools: &str) -> bool {
    let address = git::remotes(top).first().and_then(|remote| address(remote));
    let Some((address, copies)) = address.zip(own_copies()) else {
        return false;
    };
    first_in_a_while(format!("{address} is {}", top.display()))
        && Copy::of(&address, &copies, tools, COMPARE)
            .and_then(|copy| copy.is_the_same(top))
            .unwrap_or_else(|error| {
                eprintln!("nexus-workbench: a folder was not compared with {address}: {error}");
                false
            })
}

fn first_in_a_while(question: String) -> bool {
    static ASKED: LazyLock<Mutex<BTreeMap<String, Instant>>> = LazyLock::new(Mutex::default);
    let mut asked = ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    asked.retain(|_, at| at.elapsed() < AGAIN);
    asked.insert(question, Instant::now()).is_none()
}

/// The last commit of a remote's main branch, in a folder that goes away with this.
struct Copy {
    /// It holds `dir`.
    place: tempfile::TempDir,
    dir: PathBuf,
    settings: Vec<String>,
    tools: String,
    until: Instant,
}

impl Copy {
    /// Takes the commit from `address`, without its files, into a new folder in `copies`.
    fn of(address: &str, copies: &Path, tools: &str, wait: Duration) -> Result<Self, String> {
        crate::secret_files::private_dir(copies)?;
        remove_old(copies);
        let place = tempfile::Builder::new().prefix("copy-").tempdir_in(copies);
        let place = place.map_err(|error| error.to_string())?;
        let until = Instant::now() + wait;
        let mut copy = Self {
            dir: place.path().join("main"),
            settings: settings(place.path(), tools, until),
            place,
            tools: tools.into(),
            until,
        };
        // The address names one way to reach it. No answer of the remote may lead to another one.
        let scheme = address.split_once("://").map_or("ssh", |(scheme, _)| scheme);
        copy.settings.push(format!("protocol.{scheme}.allow=always"));
        let into = copy.dir.to_string_lossy().into_owned();
        copy.git(
            copy.place.path(),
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
        // The same names as in the folder itself, whose path has no links.
        copy.dir = copy.dir.canonicalize().map_err(|error| error.to_string())?;
        Ok(copy)
    }

    /// git, with nothing that runs and no settings but these.
    fn git(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        const NONE: &str = "/dev/null";
        let env = [
            ("PATH", self.tools.as_str()),
            ("GIT_CONFIG_GLOBAL", NONE),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_COUNT", "0"),
            ("GIT_ATTR_NOSYSTEM", "1"),
            ("GIT_LFS_SKIP_SMUDGE", "1"),
            ("GCM_INTERACTIVE", "never"),
            ("GIT_SSH_COMMAND", "ssh -F none -oBatchMode=yes -oConnectTimeout=8"),
        ];
        let fixed = [
            "core.hooksPath=/dev/null",
            "core.attributesFile=/dev/null",
            "core.excludesFile=/dev/null",
            "core.symlinks=false",
            "protocol.allow=never",
        ];
        let settings = fixed.into_iter().chain(self.settings.iter().map(String::as_str));
        let args: Vec<&str> = settings
            .flat_map(|setting| ["-c", setting])
            .chain(args.iter().copied())
            .collect();
        let ran = git::run_until(dir, &args, &env, None, self.until)?;
        match ran.success && ran.complete {
            true => Ok(ran.stdout),
            false => Err(ran.stderr.trim().to_string()),
        }
    }

    /// What `agent` would run by itself in the folder `below` the top.
    fn things(&self, agent: SessionAgent, below: &Path, new: &[&Thing]) -> Result<Vec<Thing>, String> {
        let patterns = patterns(below, new);
        let mut sparse = vec!["sparse-checkout", "set", "--no-cone", "--"];
        sparse.extend(patterns.iter().map(String::as_str));
        self.git(&self.dir, &sparse)?;
        self.git(&self.dir, &["checkout", "--quiet"])?;
        let folder = self.dir.join(below);
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        Ok(things_of(agent, &self.dir, &folder))
    }

    /// Whether the checkout at `top` has the files of this commit: none is changed, and there is no other one but for
    /// those that the commit itself tells git to leave out. The checkout's own git data is not looked at.
    fn is_the_same(&self, top: &Path) -> Result<bool, String> {
        self.git(&self.dir, &["read-tree", "HEAD"])?;
        let listed = self.git(&self.dir, &["ls-files", "--stage", "-z"])?;
        // A repository inside it is one entry, and git does not say what its folder has.
        let inner = listed.split('\0').filter(|line| line.starts_with("160000 "));
        let has_files = |path: &str| std::fs::read_dir(top.join(path)).is_ok_and(|mut files| files.next().is_some());
        if inner.filter_map(|line| Some(line.split_once('\t')?.1)).any(has_files) {
            return Ok(false);
        }
        let git_dir = format!("--git-dir={}", self.dir.join(".git").display());
        let work_tree = format!("--work-tree={}", top.display());
        let status = self.git(
            top,
            &[
                &git_dir,
                &work_tree,
                "status",
                "--porcelain=v1",
                "-z",
                "--no-renames",
                "--untracked-files=all",
                "--ignored=matching",
                "--ignore-submodules=all",
            ],
        )?;
        Ok(status.split('\0').filter(|line| !line.is_empty()).all(is_no_difference))
    }
}

/// Whether a line of `git status` says nothing about what an agent reads.
fn is_no_difference(line: &str) -> bool {
    let Some((state, path)) = line.split_at_checked(3) else {
        return false;
    };
    let parts: Vec<String> = path.split('/').map(str::to_ascii_lowercase).collect();
    // The system makes these.
    let made = parts
        .last()
        .is_some_and(|name| [".ds_store", "thumbs.db"].contains(&name.as_str()));
    let read = || parts.iter().any(|part| READ.iter().any(|name| part.starts_with(name)));
    match state {
        "?? " => made,
        "!! " => made || !read(),
        _ => false,
    }
}

/// Removes the copies of a Nexus that stopped halfway.
fn remove_old(copies: &Path) {
    let now = SystemTime::now();
    for entry in std::fs::read_dir(copies).into_iter().flatten().flatten() {
        let changed = entry.metadata().and_then(|meta| meta.modified());
        let age = changed.ok().and_then(|at| now.duration_since(at).ok());
        if age.is_some_and(|age| age > OLD) {
            std::fs::remove_dir_all(entry.path()).ok();
        }
    }
}

/// What git needs of this computer's settings to reach a remote. From the system's, how to connect. From the person's,
/// which sign-in helper they use and how they keep line ends. An agent may write the person's settings, so a helper
/// counts by its known name only, and runs as Nexus writes it.
fn settings(dir: &Path, tools: &str, until: Instant) -> Vec<String> {
    let read = |scope: &str| {
        let wanted = r"^(credential\..*helper|core\.autocrlf|http\.(proxy|sslbackend|sslcainfo|sslcapath))$";
        let args = ["config", scope, "--includes", "-z", "--get-regexp", wanted];
        let ran = git::run_until(dir, &args, &[("PATH", tools)], None, until);
        ran.ok()
            .filter(|ran| ran.success)
            .map(|ran| ran.stdout)
            .unwrap_or_default()
    };
    let mut kept = Vec::new();
    for scope in ["--system", "--global"] {
        for entry in read(scope).split('\0') {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
            kept.extend(setting(key, value, scope == "--system"));
        }
    }
    // Apple's git has it in a file of its own, which is neither of the two.
    if cfg!(target_os = "macos") && !kept.iter().any(|setting| setting.contains("helper=")) {
        kept.push("credential.helper=osxkeychain".into());
    }
    kept
}

/// One setting as Nexus passes it on. None: it does not.
fn setting(key: &str, value: &str, of_the_system: bool) -> Option<String> {
    if key.is_empty() || key.contains(['=', '\n']) {
        return None;
    }
    let value = match key {
        "core.autocrlf" => ["true", "false", "input"]
            .into_iter()
            .find(|known| value.eq_ignore_ascii_case(known))?,
        key if key.ends_with(".helper") => helper(value)?,
        _ if of_the_system => value,
        _ => return None,
    };
    Some(format!("{key}={value}"))
}

/// The known sign-in helper that `value` names. An empty one takes away those before it.
fn helper(value: &str) -> Option<&'static str> {
    const KNOWN: [&str; 7] = [
        "cache",
        "libsecret",
        "manager",
        "manager-core",
        "osxkeychain",
        "store",
        "wincred",
    ];
    const GH: &str = "auth git-credential";
    let value = value.trim();
    if value.is_empty() {
        return Some("");
    }
    let program = |text: &str| {
        let name = text
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .trim_matches(['"', '\'', ' ']);
        name.strip_suffix(".exe").unwrap_or(name).to_string()
    };
    if let Some(command) = value.strip_prefix('!') {
        let gh = command
            .trim()
            .strip_suffix(GH)
            .is_some_and(|gh| program(gh.trim()) == "gh");
        return gh.then_some("!gh auth git-credential");
    }
    let name = program(value.split(" --").next().unwrap_or_default());
    let name = name.strip_prefix("git-credential-").unwrap_or(&name);
    KNOWN.into_iter().find(|known| *known == name)
}

/// The settings files of each folder from the top down to `below`, and the files that the `new` things name.
fn patterns(below: &Path, new: &[&Thing]) -> BTreeSet<String> {
    let names = new.iter().flat_map(|thing| &thing.names).map(String::as_str);
    let files: BTreeSet<&str> = SETTINGS.into_iter().chain(names).collect();
    below
        .ancestors()
        .flat_map(|level| files.iter().filter_map(|file| exactly(&level.join(file))))
        .collect()
}

/// A sparse-checkout pattern for one path from the top: what git reads as a pattern in it is plain text. None: the path
/// is not in the repository.
fn exactly(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(part) => parts.push(part.to_string_lossy()),
            Component::ParentDir => drop(parts.pop()?),
            _ => return None,
        }
    }
    let plain: String = parts
        .join("/")
        .chars()
        .flat_map(|c| "*?[]\\ ".contains(c).then_some('\\').into_iter().chain([c]))
        .collect();
    Some(format!("/{plain}"))
}

#[cfg(test)]
#[path = "main_branch_tests.rs"]
mod tests;
