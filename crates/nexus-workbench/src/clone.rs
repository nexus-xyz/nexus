//! A repository cloned as a new project (`wb_project_clone`): a URL, or a GitHub `owner/repo` that the person's GitHub
//! CLI sign-in finds, cloned with `git clone --progress` into `<parent>/<name>`. The window polls where the clone stands
//! (`wb_project_clone_progress`), the same on this computer and through a Nexus host. When the host refuses the
//! machine's SSH key, the clone runs again over HTTPS, as T3 Code's does.
//!
//! On a cloud machine a clone is shallow and blobless: one commit of the default branch, without tags
//! (`--depth=1 --single-branch --no-tags --filter=blob:none`), the single-commit fetch Nexus Review's sandbox makes.
//! A large repository is then ready in seconds. Its other branches are tracked
//! at once, and its history comes after, in the background ([`deepen`]); a failure there is only logged. git fetches a
//! file's content when a checkout or a diff needs it. Its host turns this on ([`blobless_when`]). A clone on the
//! person's own computer or server stays whole, so it works offline.
//!
//! A cloud machine may start from its organization's saved copy of the repository: Gateway's builder cloned
//! it the same way (the clone alone, no setup) and left a marker that names it ([`WARM_MARKER`]). A clone of that
//! repository then moves the copy into place and fetches only its new commits, with the person's own GitHub sign-in
//! ([`warm`]). A copy that fails to update is removed, and the clone runs as usual. A usual clone runs no repository code:
//! [`project_setup`] runs a cloud machine's setup script, and has no caller in a clone.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::project_env::Secrets;
use crate::{git, process};

mod history;
mod index;
mod leftovers;
mod project_folder;
mod resume_author;
#[cfg(target_os = "linux")]
mod setup_copy;

pub use history::{ASKS_WAIT, HistoryToken, HistoryTokens, push_grant_helper, tokens_asked};

/// What a core that clones (`wb_project_clone`) says in its features.
pub const FEATURE: &str = "project-clone";

/// How long a clone may go without a word from git before it is given up on (and killed with what it started). git
/// reports about once a second while it receives objects, so only a stalled network or transport gets here.
pub const STALL_LIMIT: Duration = Duration::from_secs(5 * 60);

/// What git said last, of the lines a clone keeps for its error message.
const KEPT_LINES: usize = 40;

/// How long a cloud clone's history may take to arrive in the background ([`deepen`]) before it is given up on.
pub(crate) const DEEPEN_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Under the home folder: the marker of a saved copy, `{"repo": "<owner/name>", "path": "<its folder>"}`.
/// Gateway's builder writes it; the first clone of that repository takes the copy.
pub const WARM_MARKER: &str = ".nexus/warm/repo.json";

/// Where the setup script of a cloud machine's run is written: the project's saved script, or the Nexus default
/// ([`crate::default_setup::SCRIPT`]). It is inside the primary clone's git folder, not its working tree: git never
/// lists it as a change, so no commit can take it.
pub const SAVED_SETUP: &str = ".git/nexus-setup";

/// What a run names the project's saved script by, in its stage and its failure.
pub const SAVED_SETUP_NAME: &str = "The project's setup script";

/// What a run names the Nexus default script by, when the project has no saved script.
pub const DEFAULT_SETUP_NAME: &str = "The Nexus default setup script";

/// A repository's per-person hook, run on every boot and wake of a cloud machine once the person's credentials are in
/// place, when it is executable. The hook for steps that need the person (a login, a token-backed fetch);
/// the setup script never sees their credentials.
pub const AGENTS_RESUME: &str = ".agents/resume";

/// How long `.agents/resume` may run. It runs on every wake, so it is short: past this it is stopped and reported.
pub const AGENTS_RESUME_LIMIT: Duration = Duration::from_secs(10);

/// Under the home folder: what the last `.agents/resume` printed.
pub(crate) const AGENTS_RESUME_LOG: &str = ".nexus/agents-resume.log";

/// Under the home folder: what the last setup script printed.
pub(crate) const SETUP_LOG: &str = ".nexus/agents-setup.log";

/// The file whose presence makes clones shallow and blobless: a cloud machine's `cloud.json`. Read at each clone,
/// because Gateway may write it after the host started. None: whole clones.
static BLOBLESS_WHEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The projects whose history is being fetched right now, so a second caller waits for that fetch instead of starting
/// another one against the same `shallow.lock`.
static DEEPENING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Held while `dest`'s deepen runs.
struct Deepening(PathBuf);

impl Deepening {
    /// None when a deepen of `dest` already runs.
    fn start(dest: &Path) -> Option<Deepening> {
        let mut running = DEEPENING.lock().ok()?;
        if running.iter().any(|d| d == dest) {
            return None;
        }
        running.push(dest.to_path_buf());
        Some(Deepening(dest.to_path_buf()))
    }
}

impl Drop for Deepening {
    fn drop(&mut self) {
        if let Ok(mut running) = DEEPENING.lock() {
            running.retain(|d| d != &self.0);
        }
    }
}

fn deepening(dest: &Path) -> bool {
    DEEPENING.lock().is_ok_and(|running| running.iter().any(|d| d == dest))
}

/// The clones of a machine's own setup whose history waits for that setup to end ([`HistoryAfterSetup`]).
static AFTER_SETUP: Mutex<Vec<Deferred>> = Mutex::new(Vec::new());

/// A clone's history fetch, put off: what [`spawn_deepen`] takes.
struct Deferred {
    dest: PathBuf,
    github_https: bool,
    /// `origin` when the fetch was put off. None: it did not read, and the fetch does not run.
    origin: Option<Origin>,
}

/// `origin` as git resolves it: its URLs, after any `insteadOf`, and its fetch refspecs. A setup can change both; the
/// clone's token goes only to the `origin` the clone itself had.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Origin {
    urls: String,
    refspecs: String,
}

fn origin_of(dest: &Path, path: &str) -> Option<Origin> {
    let read = |args: &[&str]| -> Option<String> {
        let out = git_command(path, false, None)
            .arg("-C")
            .arg(dest)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    Some(Origin {
        urls: read(&["remote", "get-url", "--all", "origin"])?,
        refspecs: read(&["config", "--get-all", "remote.origin.fetch"])?,
    })
}

/// The addresses of `dest`'s `origin` as git takes them, `insteadOf` followed. Empty when it does not say.
pub(crate) fn origin_urls(dest: &Path, path: &str) -> Vec<String> {
    let urls = origin_of(dest, path).map(|origin| origin.urls).unwrap_or_default();
    urls.lines().map(String::from).collect()
}

/// The clones a setup run took and has not yet given back clean: taken back from its OS user, and its planted git
/// config and hooks taken out ([`run_setup`]). A fetch as the host's user runs neither on files it does not own nor
/// with what the setup planted. A run that stops midway leaves its clones here.
static UNCLEARED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn hold_history(repos: &[&Path]) {
    if let Ok(mut held) = UNCLEARED.lock() {
        held.extend(repos.iter().map(|repo| repo.to_path_buf()));
    }
}

fn release_history(repo: &Path) {
    if let Ok(mut held) = UNCLEARED.lock() {
        held.retain(|held| held != repo);
    }
}

/// Whether `dest`'s history fetch waits for its setup to end ([`HistoryAfterSetup`]).
#[cfg(all(test, unix))]
pub(crate) fn history_waits(dest: &Path) -> bool {
    AFTER_SETUP
        .lock()
        .is_ok_and(|waiting| waiting.iter().any(|deferred| deferred.dest == dest))
}

/// Whether no setup run holds `repo` ([`UNCLEARED`]). A poisoned lock holds every clone.
fn cleared(repo: &Path) -> bool {
    UNCLEARED.lock().is_ok_and(|held| !held.contains(&repo.to_path_buf()))
}

/// Held while a machine's own setup runs in these clones. Their history, which their clone left waiting, is fetched
/// once this goes. The setup hands the clones to its own OS user for its run ([`crate::setup_user`]): a fetch as the
/// host's user meanwhile fails on files it no longer owns.
pub struct HistoryAfterSetup {
    repos: Vec<PathBuf>,
    /// git's `PATH`, for a clone with nothing waiting.
    path: String,
    /// Where each clone's fetch asks for a new token ([`history`]). A clone with none fetches as before.
    tokens: HistoryTokens,
}

impl HistoryAfterSetup {
    pub fn new(repos: Vec<PathBuf>, path: &str) -> Self {
        Self {
            repos,
            path: path.to_string(),
            tokens: HistoryTokens::default(),
        }
    }

    /// Each clone's fetch asks its repository's source for a new token when the setup ends.
    pub fn with_tokens(mut self, tokens: HistoryTokens) -> Self {
        self.tokens = tokens;
        self
    }
}

impl Drop for HistoryAfterSetup {
    fn drop(&mut self) {
        let mut mine: Vec<Deferred> = match AFTER_SETUP.lock() {
            Ok(mut all) => {
                let (mine, rest) = std::mem::take(&mut *all)
                    .into_iter()
                    .partition(|deferred| self.repos.contains(&deferred.dest));
                *all = rest;
                mine
            }
            Err(_) => Vec::new(),
        };
        for repo in &self.repos {
            let deferred = mine
                .iter()
                .position(|deferred| &deferred.dest == repo)
                .map(|at| mine.swap_remove(at));
            if !cleared(repo) {
                eprintln!(
                    "nexus-workbench: clone {}: its history waits: the setup did not give it back clean",
                    repo.display()
                );
                continue;
            }
            // Nothing waits after a restart: a cloud machine's clone still shallow fetches all the same.
            let waits = deferred.is_some() || (blobless() && shallow(repo, &self.path));
            if !waits {
                continue;
            }
            // A new token of the repository that cloned into the folder ([`history`]).
            let token = self.tokens.of(repo);
            match deferred {
                Some(deferred) if deferred.origin.is_none() || origin_of(repo, &self.path) != deferred.origin => {
                    eprintln!(
                        "nexus-workbench: clone {}: its history is not fetched: the setup changed its origin",
                        repo.display()
                    );
                }
                Some(deferred) => match token {
                    Some(token) => history::ask_then_deepen(
                        deferred.dest,
                        self.path.clone(),
                        deferred.github_https,
                        token.source.clone(),
                    ),
                    None => spawn_deepen(deferred.dest, self.path.clone(), deferred.github_https, None),
                },
                None => {
                    // Nothing waits after a restart: a machine token goes only to the repository's own GitHub remote.
                    remove_stale_lock(repo);
                    let github_https = github_https_of(repo, &self.path);
                    let own = |token: &&HistoryToken| {
                        origin_of(repo, &self.path).is_some_and(|origin| history::origin_is(&origin.urls, &token.repo))
                    };
                    match token.filter(own) {
                        Some(token) => history::ask_then_deepen(
                            repo.clone(),
                            self.path.clone(),
                            github_https,
                            token.source.clone(),
                        ),
                        None => spawn_deepen(repo.clone(), self.path.clone(), github_https, None),
                    }
                }
            }
        }
    }
}

/// Whether `dest` is a shallow clone.
fn shallow(dest: &Path, path: &str) -> bool {
    git_command(path, false, None)
        .arg("-C")
        .arg(dest)
        .args(["rev-parse", "--is-shallow-repository"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "true")
}

/// Makes clones shallow and blobless while `marker` exists (a cloud machine's host passes its `cloud.json`); None turns
/// it off.
pub fn blobless_when(marker: Option<PathBuf>) {
    if let Ok(mut slot) = BLOBLESS_WHEN.lock() {
        *slot = marker;
    }
}

fn blobless() -> bool {
    BLOBLESS_WHEN
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .is_some_and(|marker| marker.exists())
}

/// `git clone`'s own arguments for `url`. `--progress` keeps git talking when its stderr is a pipe, so [`STALL_LIMIT`]
/// stops only a clone that really stalled. On a cloud machine (`cloud`): one commit of the branch, no tags. `branch`
/// (checked with [`branch_name`]) is checked out instead of the default branch.
fn clone_args<'a>(url: &'a str, cloud: bool, branch: Option<&'a str>) -> Vec<&'a str> {
    let mut args = vec!["clone", "--progress"];
    if cloud {
        args.extend(["--filter=blob:none", "--depth=1", "--single-branch", "--no-tags"]);
    }
    if let Some(branch) = branch {
        args.extend(["--branch", branch]);
    }
    args.extend(["--", url]);
    args
}

/// Where a repository's clone stands: its folder's name (None: the repository's own name) and its branch (None: the
/// default branch). A project's machine gets both from Gateway, per repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checkout {
    pub folder: Option<String>,
    pub branch: Option<String>,
}

impl Checkout {
    /// Why a folder or branch cannot be handed to git and the file system, if one cannot: Gateway's text is checked
    /// here, where it reaches them.
    pub fn problem(&self) -> Option<String> {
        if let Some(folder) = self.folder.as_deref().filter(|folder| !folder_name(folder)) {
            return Some(format!("{folder:?} is not a folder name."));
        }
        let branch = self.branch.as_deref().filter(|branch| !branch_name(branch))?;
        Some(format!("{branch:?} is not a branch name."))
    }
}

/// A folder in the home: a GitHub name, not hidden.
fn folder_name(name: &str) -> bool {
    github_name(name) && !name.starts_with('.')
}

/// A branch name git takes as one, and never as an option: `git check-ref-format`'s rules, and no leading `-`.
pub fn branch_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && !name.contains("/.")
        && name != "@"
        && !name
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
}

/// A GitHub token for one cloud machine's own setup at boot ([`crate::cloud_setup`]): a GitHub App token
/// that may only read the one repository, for an hour at most. git gets it as an HTTP header in its environment only
/// (`GIT_CONFIG_*`, as Gateway's warm builder does), never in its config, the remote URL or a file. It is never
/// printed: its `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct GithubAuth(String);

impl GithubAuth {
    /// None for a token that is not letters, digits, `_`, `-` and `.`. GitHub's newer installation tokens carry `-`
    /// and `.` (about 390 characters).
    pub fn new(token: &str) -> Option<GithubAuth> {
        let plain = !token.is_empty()
            && token.len() <= 512
            && token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        plain.then(|| GithubAuth(token.to_string()))
    }

    /// The header's value: the token as GitHub's basic `x-access-token` user.
    fn header(&self) -> String {
        use base64::Engine as _;
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{}", self.0));
        format!("AUTHORIZATION: basic {basic}")
    }
}

impl std::fmt::Debug for GithubAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GithubAuth(..)")
    }
}

/// git, with the GitHub CLI's sign-in for `https://github.com` when `github_https`, or `auth` for it when given, never
/// asking on a terminal.
fn git_command(path: &str, github_https: bool, auth: Option<&GithubAuth>) -> std::process::Command {
    git_command_with(path, github_https, auth, false)
}

/// [`git_command`] that, with `locked`, also ignores every credential helper the repository's or the user's config
/// names (a setup script run in a saved copy could have planted one), so only `auth` or the GitHub CLI's sign-in is asked.
fn git_command_with(path: &str, github_https: bool, auth: Option<&GithubAuth>, locked: bool) -> std::process::Command {
    let mut command = process::command("git");
    if locked {
        command.args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.https://github.com.helper=",
        ]);
    }
    // A repository's own config can name programs git runs (`core.fsmonitor`, hooks); none of them run here.
    command.args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"]);
    if let Some(auth) = auth {
        // The token goes in the header below: no helper (a planted one would receive it) is asked.
        command.args(["-c", "credential.helper="]);
        command
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader")
            .env("GIT_CONFIG_VALUE_0", auth.header());
    } else if github_https {
        // The GitHub CLI's sign-in, as `gh auth setup-git` would set it, after any helper the person has.
        command.args(["-c", "credential.https://github.com.helper=!gh auth git-credential"]);
    }
    command
        .env("PATH", path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never");
    command
}

/// After a shallow clone at `dest`: `origin`'s other branches are tracked now, so a fetch of a base branch or a switch
/// to another branch finds them, and the history is fetched in the background. The session never waits for it, and a
/// failure is only logged: the clone works without it. A clone signed in with `auth` is a machine's own setup's
/// ([`clone_with`], [`warm`]): its history waits until that setup ends ([`HistoryAfterSetup`]), and then asks for a
/// token of its own. The clone's token is not kept for it.
pub(crate) fn deepen_in_background(dest: PathBuf, path: String, github_https: bool, auth: Option<GithubAuth>) {
    if let Err(error) = track_all_branches(&dest, &path) {
        eprintln!("nexus-workbench: clone {}: {error}", dest.display());
    }
    // Read before the lock: git must not hold up the other clones' deferrals.
    let origin = auth.as_ref().and_then(|_| origin_of(&dest, &path));
    if auth.is_some()
        && let Ok(mut waiting) = AFTER_SETUP.lock()
    {
        waiting.retain(|deferred| deferred.dest != dest);
        waiting.push(Deferred {
            dest,
            github_https,
            origin,
        });
        return;
    }
    spawn_deepen(dest, path, github_https, auth);
}

/// Fetches `dest`'s history on a thread of its own, unless a deepen of it already runs or a setup run holds the clone
/// ([`UNCLEARED`]). Every history fetch starts here.
fn spawn_deepen(dest: PathBuf, path: String, github_https: bool, auth: Option<GithubAuth>) {
    if !cleared(&dest) {
        eprintln!(
            "nexus-workbench: clone {}: its history waits: a setup has the clone",
            dest.display()
        );
        return;
    }
    let Some(guard) = Deepening::start(&dest) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = guard;
        if let Err(error) = deepen(&dest, &path, github_https, auth.as_ref(), DEEPEN_LIMIT) {
            eprintln!("nexus-workbench: clone {}: {error}", dest.display());
        }
    });
}

/// Whether `dest`'s `origin` is a GitHub https URL and the GitHub CLI is there to sign it in: the test the clone itself
/// used (`plan.gh && url.starts_with("https://github.com/")`).
fn github_https_of(dest: &Path, path: &str) -> bool {
    on_path("gh", path)
        && git_command(path, false, None)
            .arg("-C")
            .arg(dest)
            .args(["config", "--get", "remote.origin.url"])
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .starts_with("https://github.com/")
            })
}

/// Completes `repo`'s history before a review worktree is made from it (a pull request's head may fork below a shallow
/// tip, and then it has no merge-base). A deepen already running is waited for, not duplicated; none running, one
/// starts with the clone's own PATH and sign-in. A deepen that outlasts `wait` goes on in the background, and this is
/// an error while the repository is still shallow. A complete repository costs one cheap check.
pub fn complete_history(repo: &Path, path: &str, wait: Duration) -> Result<(), String> {
    let shallow = || git::git(repo, &["rev-parse", "--is-shallow-repository"]).as_deref() == Ok("true");
    if !shallow() {
        return Ok(());
    }
    if !deepening(repo) {
        remove_stale_lock(repo);
        spawn_deepen(repo.to_path_buf(), path.to_string(), github_https_of(repo, path), None);
    }
    let until = Instant::now() + wait;
    while deepening(repo) {
        if Instant::now() >= until {
            return Err(
                "The project's history is still arriving, so the review worktree wasn't made. Try again in a few \
                 minutes."
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if shallow() {
        return Err(
            "The project's history could not be fetched, so the review worktree wasn't made. Check the \
                    connection and the GitHub sign-in, then try again."
                .into(),
        );
    }
    Ok(())
}

/// A `shallow.lock` older than [`DEEPEN_LIMIT`] was left by a fetch that died: removed.
fn remove_stale_lock(dest: &Path) {
    let lock = dest.join(".git").join("shallow.lock");
    let stale = std::fs::metadata(&lock)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age > DEEPEN_LIMIT);
    if stale {
        let _ = std::fs::remove_file(&lock);
    }
}

/// [`resume_deepen`], on a cloud machine only.
pub fn resume_deepen_if_blobless(dest: PathBuf, path: String) {
    if blobless() {
        resume_deepen(dest, path);
    }
}

/// Picks up a deepen a closed host left unfinished: when the project at `dest` is still shallow, its history is fetched
/// in the background again, signed in as the clone was. A stale `shallow.lock` (older than [`DEEPEN_LIMIT`]) is removed
/// first.
pub fn resume_deepen(dest: PathBuf, path: String) {
    if !shallow(&dest, &path) {
        return;
    }
    remove_stale_lock(&dest);
    let github_https = github_https_of(&dest, &path);
    spawn_deepen(dest, path, github_https, None);
}

/// `origin`'s fetch refspec back to every branch: `--single-branch` narrowed it to the one cloned.
fn track_all_branches(dest: &Path, path: &str) -> Result<(), String> {
    let out = git_command(path, false, None)
        .arg("-C")
        .arg(dest)
        .args(["remote", "set-branches", "origin", "*"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not track origin's branches: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Fetches the rest of a shallow clone's history from `origin`, within `limit`: still without tags, and still
/// blobless (the clone keeps its filter in its config).
fn deepen(
    dest: &Path,
    path: &str,
    github_https: bool,
    auth: Option<&GithubAuth>,
    limit: Duration,
) -> Result<(), String> {
    // With the GitHub CLI's sign-in, a helper the copy's config names (a saved copy's setup could have planted one)
    // must not be asked for the token first: the config is locked, as in the saved copy's own fetch.
    let mut command = match (auth, history::push_helper()) {
        // No machine token, and the machine has a push grant: its helper signs in, as the agents' own git does.
        (None, Some(helper)) => {
            let mut command = git_command_with(path, false, None, true);
            command.args([
                "-c",
                &format!("credential.https://github.com.helper={helper}"),
                "-c",
                "credential.https://github.com.useHttpPath=true",
            ]);
            command
        }
        _ => git_command_with(path, github_https, auth, github_https),
    };
    command
        .arg("-C")
        .arg(dest)
        // Never into submodules: the setup may have set them up, and their remotes were never checked.
        .args([
            "fetch",
            "--quiet",
            "--unshallow",
            "--no-tags",
            "--no-recurse-submodules",
            "origin",
        ]);
    let out = git::output_within(command, limit)
        .map_err(|error| format!("could not run git: {error}"))?
        .ok_or_else(|| format!("its history did not arrive within {}", git::seconds(limit)))?;
    if out.success {
        Ok(())
    } else {
        Err(format!("could not fetch its history: {}", out.stderr.trim()))
    }
}

const SOURCE_HELP: &str = "Paste a repository URL (https://… or git@…:…), or a GitHub repository as owner/name.";

/// Where a clone stands, as git last said it: `Receiving objects` at 45%.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: String,
    pub percent: Option<u8>,
}

impl Progress {
    pub fn stage(stage: &str) -> Progress {
        Progress {
            stage: stage.into(),
            percent: None,
        }
    }
}

/// What the person typed, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// `owner/repo` on GitHub.
    GitHub { owner: String, repo: String },
    /// A URL git clones as it is.
    Url(String),
}

/// Reads a repository URL (`https://`, `http://`, `ssh://`, `git://`, `file://`, `user@host:path`,
/// `github.com/owner/repo`) or a GitHub `owner/repo`.
pub fn parse(text: &str) -> Result<Source, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return Err(SOURCE_HELP.into());
    }
    if let Some(rest) = text.strip_prefix("github.com/") {
        return Ok(Source::Url(format!("https://github.com/{rest}")));
    }
    if let Some((scheme, rest)) = text.split_once("://") {
        let known = ["https", "http", "ssh", "git", "file"].contains(&scheme.to_ascii_lowercase().as_str());
        return if known && !rest.is_empty() {
            Ok(Source::Url(text.into()))
        } else {
            Err(SOURCE_HELP.into())
        };
    }
    if scp_like(text) {
        return Ok(Source::Url(text.into()));
    }
    let mut parts = text.split('/');
    if let (Some(owner), Some(repo), None) = (parts.next(), parts.next(), parts.next()) {
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if github_name(owner) && github_name(repo) && !owner.starts_with('.') {
            return Ok(Source::GitHub {
                owner: owner.into(),
                repo: repo.into(),
            });
        }
    }
    Err(SOURCE_HELP.into())
}

/// A GitHub owner's or repository's name: letters, digits, `-`, `_` and `.`, not starting with `-` (an option to `gh`).
pub(crate) fn github_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// `user@host:path`, git's short form of an SSH URL.
fn scp_like(text: &str) -> bool {
    text.split_once(':').is_some_and(|(head, path)| {
        !path.is_empty()
            && !head.contains('/')
            && head
                .split_once('@')
                .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty())
    })
}

fn is_ssh(url: &str) -> bool {
    url.get(..6).is_some_and(|scheme| scheme.eq_ignore_ascii_case("ssh://")) || scp_like(url)
}

/// The same repository over HTTPS: `git@github.com:o/r.git` and `ssh://git@github.com:22/o/r` are
/// `https://github.com/o/r.git` and `https://github.com/o/r`. None for a URL that is not SSH.
pub fn https_of(url: &str) -> Option<String> {
    let (host, path) = if is_ssh(url) && url.contains("://") {
        let (authority, path) = url.get(6..)?.split_once('/')?;
        let host = authority.rsplit('@').next()?;
        (host.split(':').next()?, path)
    } else if scp_like(url) {
        let (head, path) = url.split_once(':')?;
        (head.rsplit('@').next()?, path.trim_start_matches('/'))
    } else {
        return None;
    };
    (!host.is_empty() && !path.is_empty()).then(|| format!("https://{host}/{path}"))
}

/// The folder a clone of `url` goes in: its last part, without `.git`.
pub fn name_of(url: &str) -> Option<String> {
    let last = url.trim_end_matches('/').rsplit(['/', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '\0'])).then(|| name.to_string())
}

/// What a clone does: the URLs it tries in order (the next only when the one before was refused for its SSH key), the
/// folder's name, whether the GitHub CLI signs git in to github.com over HTTPS, and the branch to check out (None: the
/// default branch; checked with [`branch_name`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub urls: Vec<String>,
    pub name: String,
    pub gh: bool,
    pub branch: Option<String>,
}

/// The plan for `source`, with `path` (the agents' `PATH`) to find `gh`. A GitHub `owner/repo` is looked up with the
/// GitHub CLI, which says whether the person can reach it and whether they clone over SSH (`git_protocol`). Without the
/// CLI, it is cloned over HTTPS, which reaches a public repository.
pub fn plan(source: &Source, path: &str) -> Result<Plan, String> {
    let gh = on_path("gh", path);
    let (urls, name) = match source {
        Source::Url(url) => {
            let name = name_of(url).ok_or_else(|| format!("{url} doesn't name a repository."))?;
            let mut urls = vec![url.clone()];
            urls.extend(is_ssh(url).then(|| https_of(url)).flatten());
            (urls, name)
        }
        Source::GitHub { owner, repo } if gh => github(owner, repo, path)?,
        Source::GitHub { owner, repo } => (vec![format!("https://github.com/{owner}/{repo}.git")], repo.clone()),
    };
    Ok(Plan {
        urls,
        name,
        gh,
        branch: None,
    })
}

/// `owner/repo` as the GitHub CLI knows it: its URLs (SSH first when that is the person's protocol) and its name.
fn github(owner: &str, repo: &str, path: &str) -> Result<(Vec<String>, String), String> {
    let full = format!("{owner}/{repo}");
    let view = gh(path, &["repo", "view", &full, "--json", "name,url,sshUrl"])?;
    let view: serde_json::Value =
        serde_json::from_str(&view).map_err(|_| format!("The GitHub CLI didn't describe {full}."))?;
    let field = |key: &str| view[key].as_str().filter(|text| !text.is_empty()).map(String::from);
    let https = field("url")
        .map(|url| format!("{url}.git"))
        .ok_or_else(|| format!("The GitHub CLI didn't describe {full}."))?;
    let name = field("name").unwrap_or_else(|| repo.to_string());
    let ssh = gh(path, &["config", "get", "git_protocol", "-h", "github.com"]).is_ok_and(|protocol| protocol == "ssh");
    let urls = match field("sshUrl") {
        Some(url) if ssh => vec![url, https],
        _ => vec![https],
    };
    Ok((urls, name))
}

fn gh(path: &str, args: &[&str]) -> Result<String, String> {
    let mut command = process::command("gh");
    command
        .args(args)
        .env("PATH", path)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    let out = git::output_within(command, git::GH_LIMIT)
        .map_err(|error| format!("Could not run the GitHub CLI: {error}"))?
        .ok_or_else(|| {
            format!(
                "GitHub didn't answer within {}. Try again.",
                git::seconds(git::GH_LIMIT)
            )
        })?;
    if out.success {
        Ok(out.stdout.trim().to_string())
    } else {
        Err(git::gh_error(&out.stderr))
    }
}

/// Whether `program` is in one of `path`'s folders.
pub fn on_path(program: &str, path: &str) -> bool {
    let names: &[String] = &if cfg!(windows) {
        vec![format!("{program}.exe"), format!("{program}.cmd")]
    } else {
        vec![program.to_string()]
    };
    std::env::split_paths(path).any(|dir| names.iter().any(|name| dir.join(name).is_file()))
}

/// `<parent>/<name>`, with a leading `~` read as `home` (an empty parent is `home`), and `parent` made when missing.
/// Refuses a relative parent, and a destination that already holds anything; an empty one is taken away, so a failed
/// clone can remove all it made.
pub fn destination(parent: &str, name: &str, home: &Path) -> Result<PathBuf, String> {
    let parent = parent_folder(parent, home);
    if !parent.is_absolute() {
        return Err("Choose the folder by its full path, or start it with ~/.".into());
    }
    let dest = parent.join(name);
    let taken = || {
        format!(
            "{} already exists. Open it with Add project, or choose another folder.",
            dest.display()
        )
    };
    match std::fs::read_dir(&dest).map(|mut entries| entries.next().is_some()) {
        Ok(true) => return Err(taken()),
        Ok(false) => std::fs::remove_dir(&dest).map_err(|_| taken())?,
        Err(_) if dest.exists() => return Err(taken()),
        Err(_) => {}
    }
    std::fs::create_dir_all(&parent).map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    Ok(dest)
}

/// The folder `parent` names: a leading `~` is `home`, and an empty one is `home`.
pub(crate) fn parent_folder(parent: &str, home: &Path) -> PathBuf {
    let parent = parent.trim();
    match parent.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => home.join(&rest[1..]),
        _ if parent.is_empty() => home.to_path_buf(),
        _ => PathBuf::from(parent),
    }
}

/// The GitHub `owner/name` that `source` names, lowercased, as Gateway keys its saved copies; None for a repository
/// elsewhere.
pub fn github_key(source: &Source) -> Option<String> {
    let path = match source {
        Source::GitHub { owner, repo } => format!("{owner}/{repo}"),
        Source::Url(url) => {
            let https = https_of(url).unwrap_or_else(|| url.clone());
            let rest = https
                .strip_prefix("https://")
                .or_else(|| https.strip_prefix("http://"))?;
            let (host, path) = rest.split_once('/')?;
            if !host.eq_ignore_ascii_case("github.com") {
                return None;
            }
            path.trim_end_matches('/').to_string()
        }
    };
    let path = path.strip_suffix(".git").unwrap_or(&path);
    let (owner, repo) = path.split_once('/')?;
    (github_name(owner) && github_name(repo) && !owner.starts_with('.'))
        .then(|| format!("{owner}/{repo}").to_ascii_lowercase())
}

/// On a cloud machine whose saved copy is of `source` ([`WARM_MARKER`]): the copy, moved to `<parent>/<name>` and
/// brought up to date with the default branch's newest commit, as the clone's project. None when there is no such
/// copy, or it failed to update: it is removed then, and the caller clones as usual. The marker goes either way, so
/// only the first clone takes the copy. `auth` signs git in instead of the person's GitHub CLI (a machine's own setup).
/// `chosen` hears the clone's folder before the copy moves there or git touches it, so a caller that saves its state can
/// remove a copy cut off midway, as it does a clone. `at` names the folder and the branch: the copy holds the default
/// branch, so a named branch is fetched and checked out instead.
#[allow(clippy::too_many_arguments)]
pub fn warm(
    source: &Source,
    at: &Checkout,
    parent: &str,
    home: &Path,
    path: &str,
    auth: Option<&GithubAuth>,
    chosen: &dyn Fn(&Path),
    progress: &dyn Fn(Progress),
) -> Option<PathBuf> {
    if !blobless() {
        return None;
    }
    take_copy(source, at, parent, home, path, auth, chosen, progress)
}

#[allow(clippy::too_many_arguments)]
fn take_copy(
    source: &Source,
    at: &Checkout,
    parent: &str,
    home: &Path,
    path: &str,
    auth: Option<&GithubAuth>,
    chosen: &dyn Fn(&Path),
    progress: &dyn Fn(Progress),
) -> Option<PathBuf> {
    let marker = home.join(WARM_MARKER);
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&marker).ok()?).ok()?;
    let repo = saved["repo"].as_str()?.to_string();
    let copy = PathBuf::from(saved["path"].as_str()?);
    if github_key(source).as_deref() != Some(repo.as_str()) || !copy.join(".git").is_dir() {
        return None;
    }
    let _ = std::fs::remove_file(&marker);
    progress(Progress::stage(&format!("Starting from a saved copy of {repo}")));
    match refresh(source, at, &copy, parent, home, path, auth, chosen) {
        Ok(dest) => Some(dest),
        Err((dest, error)) => {
            eprintln!("nexus-workbench: the saved copy of {repo} did not update, so it is cloned: {error}");
            let _ = std::fs::remove_dir_all(&dest);
            progress(Progress::stage("Cloning the repository"));
            None
        }
    }
}

/// Brings the clone of GitHub's `source`, at `dest`, to the newest commit of `at`'s branch, else of the default one.
/// `dest` stays where it is. What git does not track stays too.
pub(crate) fn refresh_at(
    source: &Source,
    at: &Checkout,
    dest: &Path,
    path: &str,
    auth: &GithubAuth,
) -> Result<(), String> {
    let (Some(parent), Some(name)) = (dest.parent(), dest.file_name().and_then(|name| name.to_str())) else {
        return Err("no folder name".into());
    };
    let at = Checkout {
        folder: Some(name.to_string()),
        branch: at.branch.clone(),
    };
    let parent = parent.to_string_lossy();
    refresh(source, &at, dest, &parent, Path::new("/"), path, Some(auth), &|_| {})
        .map(drop)
        .map_err(|(_, error)| error)
}

/// Moves the saved copy at `copy` to the clone's folder (`at`'s, else the repository's name), and fetches and checks
/// out `origin`'s default branch, or `at`'s branch, at its newest commit, shallow and blobless as a clone. Its history
/// follows in the background ([`deepen`]). `chosen` hears the clone's folder first. On an error, where the copy is now.
#[allow(clippy::too_many_arguments)]
fn refresh(
    source: &Source,
    at: &Checkout,
    copy: &Path,
    parent: &str,
    home: &Path,
    path: &str,
    auth: Option<&GithubAuth>,
    chosen: &dyn Fn(&Path),
) -> Result<PathBuf, (PathBuf, String)> {
    let failed = |at: &Path, error: String| (at.to_path_buf(), error);
    if let Some(problem) = at.problem() {
        return Err(failed(copy, problem));
    }
    let name = match (&at.folder, source) {
        (Some(folder), _) => Some(folder.clone()),
        (None, Source::GitHub { repo, .. }) => Some(repo.clone()),
        (None, Source::Url(url)) => name_of(url),
    }
    .ok_or_else(|| failed(copy, "no folder name".into()))?;
    let dest = if parent_folder(parent, home).join(&name) == copy {
        chosen(copy);
        copy.to_path_buf()
    } else {
        let dest = destination(parent, &name, home).map_err(|error| failed(copy, error))?;
        chosen(&dest);
        std::fs::rename(copy, &dest).map_err(|error| failed(copy, format!("could not move it: {error}")))?;
        dest
    };
    // The copy's config came from Gateway's builder: it must hold nothing a fresh clone lacks.
    let TakenOut { found, clean } = take_out_planted_config(&dest, path);
    if !found.is_empty() {
        return Err(failed(&dest, format!("the copy's git config had {}", found.join(", "))));
    }
    if !clean {
        return Err(failed(&dest, "the copy's git folder could not be checked".into()));
    }
    let github_https = on_path("gh", path);
    let git = |args: &[&str]| -> Result<(), String> {
        let mut command = git_command_with(path, github_https, auth, true);
        command.arg("-C").arg(&dest).args(args);
        let out = git::output_within(command, STALL_LIMIT)
            .map_err(|error| format!("could not run git: {error}"))?
            .ok_or_else(|| format!("git {} did not finish within {}", args[0], git::seconds(STALL_LIMIT)))?;
        if out.success {
            Ok(())
        } else {
            Err(format!("git {}: {}", args[0], out.stderr.trim()))
        }
    };
    match at.branch.as_deref() {
        None => {
            git(&["fetch", "--quiet", "--depth=1", "--no-tags", "origin", "HEAD"])
                .map_err(|error| failed(&dest, error))?;
            git(&["reset", "--quiet", "--hard", "FETCH_HEAD"]).map_err(|error| failed(&dest, error))?;
        }
        // The base branch, as a clone with `--branch` has it: a local branch of that name at its newest commit.
        Some(branch) => {
            git(&["fetch", "--quiet", "--depth=1", "--no-tags", "origin", branch])
                .map_err(|error| failed(&dest, error))?;
            git(&["checkout", "--quiet", "--force", "-B", branch, "FETCH_HEAD"])
                .map_err(|error| failed(&dest, error))?;
        }
    }
    // A new checkout in the folder: a hold an earlier setup left on it is not this one's.
    release_history(&dest);
    deepen_in_background(dest.clone(), path.to_string(), github_https, auth.cloned());
    Ok(dest)
}

/// On a cloud machine: runs the setup script written at `dest`'s [`SAVED_SETUP`] once, in the project's folder
/// ([`project_folder`]), until it is silent for [`crate::setup::SILENCE`], with what it printed in [`SETUP_LOG`]. `name` is what the
/// stage and a failure call the script ([`SAVED_SETUP_NAME`] or [`DEFAULT_SETUP_NAME`]). Ok when it finished well. A
/// failure (a non-zero exit, a run stopped for its silence or that could not start, a git folder that cannot be made
/// clean) answers why, for the person: the clone stands either way. On a cloud machine the script runs in copies of the
/// clones (`setup_copy`), and `report` says which of its changes the clones did not get. Where it runs in the clones,
/// git hooks and settings that it added do not stay, and the log says so ([`leftovers`]). `others` are the project's other repositories beside `dest`: the
/// setup's user gets them too, and they are checked alike. `secrets` are the project's ([`crate::project_env`]): only
/// the script's environment gets them, and its log and failure never show one. `early` lets an
/// agent work in the clones meanwhile ([`Early`]).
#[allow(clippy::too_many_arguments)]
pub fn project_setup(
    dest: &Path,
    others: &[PathBuf],
    name: &str,
    home: &Path,
    path: &str,
    secrets: &Secrets,
    progress: &dyn Fn(Progress),
    early: Option<Early>,
    report: &mut RunReport,
) -> Result<(), String> {
    if !blobless() {
        return Ok(());
    }
    let run = Run {
        name,
        silence: crate::setup::SILENCE,
        separate: true,
        copied: true,
        end: END_SETUP_USER,
        early,
        began: None,
        begins: None,
    };
    end_earlier_run(name)?;
    run_setup(dest, others, home, path, &run, secrets, progress, report)
}

/// What a setup run says beside how it ended.
#[derive(Default)]
pub struct RunReport {
    /// Why it failed, for Gateway.
    pub failure: Option<crate::cloud_setup::FailureReport>,
    /// What it changed that the clones did not get.
    pub changes: Option<crate::cloud_setup::Changes>,
    /// It was to run again beside the agent and did not start: it could not be kept apart.
    not_apart: bool,
}

/// Ends a run of the setup user's that its host left behind, which can go on in a home folder that was replaced
/// meanwhile: two runs of one script never overlap.
fn end_earlier_run(name: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        crate::setup_user::end_all()
            .map_err(|why| format!("{name} could not run: its earlier run could not be stopped: {why}"))?;
        crate::setup_user::ports::open();
    }
    #[cfg(not(target_os = "linux"))]
    let _ = name;
    Ok(())
}

/// The setup script run as the host's own user: tests of what does not depend on the user.
#[cfg(all(test, unix))]
pub(crate) fn run_project_setup(
    dest: &Path,
    others: &[PathBuf],
    home: &Path,
    path: &str,
    silence: Duration,
    progress: &dyn Fn(Progress),
) -> Result<(), String> {
    let run = Run {
        name: SAVED_SETUP_NAME,
        silence,
        separate: false,
        copied: true,
        end: END_SETUP_USER,
        early: None,
        began: None,
        begins: None,
    };
    run_setup(
        dest,
        others,
        home,
        path,
        &run,
        &Secrets::default(),
        progress,
        &mut RunReport::default(),
    )
}

/// [`run_project_setup`] with the project's `secrets`; it also answers the failure report Gateway would get.
#[cfg(all(test, unix))]
pub(crate) fn run_project_setup_with(
    dest: &Path,
    home: &Path,
    path: &str,
    silence: Duration,
    secrets: &Secrets,
) -> (Result<(), String>, Option<crate::cloud_setup::FailureReport>) {
    let mut report = RunReport::default();
    let run = Run {
        name: SAVED_SETUP_NAME,
        silence,
        separate: false,
        copied: true,
        end: END_SETUP_USER,
        early: None,
        began: None,
        begins: None,
    };
    let result = run_setup(dest, &[], home, path, &run, secrets, &|_| {}, &mut report);
    (result, report.failure)
}

/// The setup script run as its own OS user, as on a cloud machine ([`crate::setup_user`]).
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn run_project_setup_as_user(
    dest: &Path,
    others: &[PathBuf],
    home: &Path,
    path: &str,
    silence: Duration,
    secrets: &Secrets,
) -> (Result<(), String>, RunReport) {
    let run = Run {
        name: SAVED_SETUP_NAME,
        silence,
        separate: true,
        copied: true,
        end: END_SETUP_USER,
        early: None,
        began: None,
        begins: None,
    };
    let mut report = RunReport::default();
    if let Err(why) = end_earlier_run(run.name) {
        return (Err(why), report);
    }
    let result = run_setup(dest, others, home, path, &run, secrets, &|_| {}, &mut report);
    (result, report)
}

/// [`run_project_setup_as_user`] while an agent works, which starts at `early`.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn run_project_setup_early(
    dest: &Path,
    home: &Path,
    path: &str,
    silence: Duration,
    early: Early,
    end: EndAll,
) -> (Result<(), String>, RunReport) {
    let run = Run {
        name: SAVED_SETUP_NAME,
        silence,
        separate: true,
        copied: true,
        end,
        early: Some(early),
        began: None,
        begins: None,
    };
    let mut report = RunReport::default();
    let none = Secrets::default();
    let result = run_setup(dest, &[], home, path, &run, &none, &|_| {}, &mut report);
    (result, report)
}

/// [`run_project_setup_as_user`] of one repository, in its clone when not `copied`, with what ends the script's
/// processes.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn run_project_setup_ending(
    dest: &Path,
    home: &Path,
    path: &str,
    silence: Duration,
    copied: bool,
    end: EndAll,
) -> (Result<(), String>, RunReport) {
    let run = Run {
        name: SAVED_SETUP_NAME,
        silence,
        separate: true,
        copied,
        end,
        early: None,
        began: None,
        begins: None,
    };
    let mut report = RunReport::default();
    let secrets = Secrets::default();
    let result = run_setup(dest, &[], home, path, &run, &secrets, &|_| {}, &mut report);
    (result, report)
}

/// Runs before the script starts, once it has copies of its own, cannot see the host's processes and is kept to its own
/// local ports: an agent may work in the clones from then on. Not called where the machine cannot give that.
pub type Early<'a> = &'a dyn Fn();

/// A repository as a setup script that runs beside the agent found it: what a run again needs to make it once more
/// ([`setup_again`]). Its settings may hold an address with a password: it is kept with the host's own state.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Began {
    /// The checked-out commit.
    pub(crate) commit: String,
    /// git's settings file.
    pub(crate) settings: String,
    /// The commits its history ends at, when it is not whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) shallow: Option<String>,
}

impl std::fmt::Debug for Began {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Began")
            .field("commit", &self.commit)
            .finish_non_exhaustive()
    }
}

/// Each of `repos` as it is now. None at all when one has no commit or cannot be read.
pub(crate) fn as_they_are(repos: &[&Path], path: &str) -> Vec<Began> {
    let one = |repo: &&Path| {
        let said = asked(
            repo,
            path,
            &["rev-parse", "--verify", "--quiet", "HEAD"],
            ANSWERS_WITHIN,
        )?;
        let git_dir = repo.join(".git");
        Some(Began {
            commit: Some(said.trim().to_string()).filter(|commit| !commit.is_empty())?,
            settings: std::fs::read_to_string(git_dir.join("config")).ok()?,
            shallow: match std::fs::read_to_string(git_dir.join("shallow")) {
                Ok(shallow) => Some(shallow),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => return None,
            },
        })
    };
    repos.iter().map(one).collect::<Option<_>>().unwrap_or_default()
}

/// After a host that stopped while the setup ran beside the agent: ends what is left of that run. The clone `dest` stays
/// as it is. False when a process of it may live.
pub(crate) fn setup_cut_off(dest: &Path, home: &Path) -> bool {
    #[cfg(target_os = "linux")]
    let ended = match crate::setup_user::end_all() {
        Ok(()) => {
            crate::setup_user::ports::open();
            setup_copy::clear_left(home, Path::new(OUTSIDE));
            true
        }
        Err(why) => {
            eprintln!("nexus-workbench: could not stop an earlier setup script: {why}");
            false
        }
    };
    #[cfg(not(target_os = "linux"))]
    let ended = true;
    if let Err(error) = resume_author::cut_off(home, dest) {
        eprintln!("nexus-workbench: could not compare {AGENTS_RESUME}: {error}");
    }
    ended
}

/// Runs the script of a setup that was cut off beside the agent again, with the repositories as they were when it
/// `began`. The clones are the agent's meanwhile: the run gets copies, or None: it did not start, as this
/// machine cannot keep it apart now, or `begins`, asked right before the script begins, said no. Call it after
/// [`setup_cut_off`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_again(
    dest: &Path,
    others: &[PathBuf],
    name: &str,
    home: &Path,
    path: &str,
    secrets: &Secrets,
    began: &[Began],
    begins: &dyn Fn() -> bool,
    report: &mut RunReport,
) -> Option<Result<(), String>> {
    let run = Run {
        name,
        silence: crate::setup::SILENCE,
        separate: true,
        copied: true,
        end: END_SETUP_USER,
        early: None,
        began: Some(began),
        begins: Some(begins),
    };
    let ran = run_setup(dest, others, home, path, &run, secrets, &|_| {}, report);
    (!report.not_apart).then_some(ran)
}

/// Ends every process of the setup's user. An error when one may be left.
type EndAll = fn() -> Result<(), String>;

#[cfg(target_os = "linux")]
const END_SETUP_USER: EndAll = crate::setup_user::end_all;
#[cfg(not(target_os = "linux"))]
const END_SETUP_USER: EndAll = || Ok(());

/// How one setup run goes: what it calls its script, how long it may print nothing, whether it runs as its own OS user,
/// and what ends that user's processes.
struct Run<'a> {
    name: &'a str,
    silence: Duration,
    separate: bool,
    /// Whether that user gets copies of the clones, on a machine that can give them.
    copied: bool,
    end: EndAll,
    early: Option<Early<'a>>,
    /// What a run that was cut off began with, one for each repository. An agent works in the clones: this run
    /// goes apart from it or not at all.
    began: Option<&'a [Began]>,
    /// Asked once all is ready, right before the script begins: false, and it does not.
    begins: Option<&'a dyn Fn() -> bool>,
}

/// Runs the script at `dest`'s [`SAVED_SETUP`] in the project's folder ([`project_folder`]); as its own OS user when
/// `separate` ([`crate::setup_user`]), which every cloud machine's setup is. Where that user cannot be had (not Linux,
/// no passwordless sudo), the setup fails: it never runs as the host's user instead.
#[allow(clippy::too_many_arguments)]
fn run_setup(
    dest: &Path,
    others: &[PathBuf],
    home: &Path,
    path: &str,
    run: &Run,
    secrets: &Secrets,
    progress: &dyn Fn(Progress),
    report: &mut RunReport,
) -> Result<(), String> {
    let Run {
        name,
        silence,
        separate,
        copied,
        end,
        early: _,
        began,
        begins,
    } = *run;
    let script = dest.join(SAVED_SETUP);
    if !executable(&script) {
        return Err(format!("{name} was not written to {}.", script.display()));
    }
    progress(Progress::stage("Running the setup script"));
    let repos: Vec<&Path> = std::iter::once(dest)
        .chain(others.iter().map(PathBuf::as_path))
        .collect();
    let run_id = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let mut timed = Timed::start();
    if separate && name == DEFAULT_SETUP_NAME && nothing_to_install(&repos, home, path) {
        timed.step("the check for something to install");
        return Ok(());
    }
    // Made before the clones are handed over, so a failure here leaves nothing to take back.
    let folder = match project_folder::ProjectFolder::make(&project_folder::parent(separate), &run_id, &repos) {
        Ok(folder) => folder,
        Err(error) => {
            let why = format!("{name} could not run: could not make the project's folder: {error}");
            eprintln!("nexus-workbench: {why}");
            if let Err(error) = write_log(&home.join(SETUP_LOG), &format!("failed\n{why}\n")) {
                eprintln!("nexus-workbench: could not write the setup log: {error}");
            }
            return Err(format!("{why}. Its output is in ~/{SETUP_LOG}."));
        }
    };
    #[cfg(target_os = "linux")]
    let prepared = if separate {
        crate::setup_user::prepare(home)
    } else {
        Ok(())
    };
    timed.step("its user");
    // The settings that are taken out of the clones before they are copied.
    #[cfg(target_os = "linux")]
    let mut taken_out = Vec::new();
    // The run's own copies: the clones stay the host's, and nothing of the setup's git config or hooks reaches them.
    #[cfg(target_os = "linux")]
    // An agent works in the clones of a run again: their settings are not touched.
    let copies = if separate && copied && (began.is_some() || all_clean(&repos, path, &mut taken_out)) {
        timed.step("the check of the clones");
        prepared
            .is_ok()
            .then(|| setup_copies(home, &run_id, &repos, run.early.is_some(), began, path))
            .flatten()
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let in_clones = copies.is_none();
    #[cfg(target_os = "linux")]
    let (copies, hidden) = copies.map_or((None, false), |(copies, hidden)| (Some(copies), hidden));
    #[cfg(target_os = "linux")]
    if let Some(early) = run.early.filter(|_| hidden) {
        early();
    }
    #[cfg(not(target_os = "linux"))]
    let (in_clones, hidden) = {
        let _ = (copied, run.early);
        (true, false)
    };
    if began.is_some() && !hidden {
        report.not_apart = true;
        return Err(format!("{name} could not run apart from the agent."));
    }
    let note_resume =
        || resume_author::before_setup(home, dest).map_err(|error| format!("could not note {AGENTS_RESUME}: {error}"));
    if in_clones {
        if let Err(error) = note_resume() {
            let why = format!("{name} could not run: {error}");
            eprintln!("nexus-workbench: {why}");
            return Err(why);
        }
        // No history fetch until each clone is back and clean: a run that stops before that leaves them held.
        hold_history(&repos);
    }
    timed.step("its own copies");
    // The clones the script itself runs in: none when it has its copies.
    let used: &[&Path] = if in_clones { &repos } else { &[] };
    // Their hooks before the setup user gets them: one it adds or changes would run later as the host's user.
    let hooks_before: Vec<_> = used.iter().map(|repo| hooks_of(repo)).collect();
    // A person can have edited files since an earlier run.
    let differed: Vec<_> = used
        .iter()
        .map(|repo| index::differing_without_filters(repo, path))
        .collect();
    if separate && in_clones {
        #[cfg(target_os = "linux")]
        // A clone handed over in part goes back whole.
        let handed = prepared.and_then(|()| {
            repos
                .iter()
                .try_for_each(|repo| crate::setup_user::hand_over(repo))
                .inspect_err(|_| {
                    for repo in &repos {
                        let _ = crate::setup_user::take_back(repo);
                    }
                })
        });
        #[cfg(not(target_os = "linux"))]
        let handed: Result<(), String> = Err("a separate setup user needs Linux".into());
        if let Err(why) = handed {
            let why = format!("{name} could not run as its own user: {why}");
            eprintln!("nexus-workbench: {why} in {}", dest.display());
            if let Err(error) = write_log(&home.join(SETUP_LOG), &format!("failed\n{why}\n")) {
                eprintln!("nexus-workbench: could not write the setup log: {error}");
            }
            return Err(format!("{why}. Its output is in ~/{SETUP_LOG}."));
        }
    }
    if begins.is_some_and(|begins| !begins()) {
        report.not_apart = true;
        return Err(format!("{name} could not run: that it began could not be saved."));
    }
    let mut ended = Ok(());
    let ran = if separate {
        #[cfg(target_os = "linux")]
        let ran = {
            let run = crate::setup_user::run(
                &script,
                folder.path(),
                &copies.as_ref().map(setup_mounts).unwrap_or_default(),
                hidden,
                path,
                SETUP_RUN_VAR,
                &run_id,
                silence,
                secrets,
                end,
            );
            ended = run.ended;
            run.ran
        };
        #[cfg(not(target_os = "linux"))]
        let ran = {
            ended = end();
            Err(std::io::Error::other("a separate setup user needs Linux"))
        };
        ran
    } else {
        let mut command = process::command(&script);
        // Repository code gets a short list of variables: nothing of the host's environment (its tokens, its grant),
        // and the project's secrets, whose names are never these ([`crate::project_env::reserved`]).
        command
            .current_dir(folder.path())
            .env_clear()
            .envs(secrets.pairs().iter().cloned())
            .env("PATH", path)
            .env("HOME", home)
            .env("LANG", "C.UTF-8")
            .env(SETUP_RUN_VAR, &run_id);
        git::output_ending_all_until_silent(command, None, silence, &|| {})
    };
    let (said, why) = match ran {
        Ok(Some(out)) => {
            let why = (!out.success).then(|| {
                let last = format!("{}\n{}", out.stdout, out.stderr)
                    .lines()
                    .map(str::trim)
                    .rfind(|line| !line.is_empty())
                    .map(|line| format!(": {}", line.chars().take(200).collect::<String>()))
                    .unwrap_or_default();
                format!("{name} failed{last}")
            });
            let said = format!(
                "{}\n{}{}",
                if out.success { "done" } else { "failed" },
                out.stdout,
                out.stderr
            );
            if !out.success {
                report.failure = Some(crate::cloud_setup::FailureReport {
                    reason: format!("{name} failed"),
                    output: setup_report_output(out, secrets).map(std::sync::Arc::new),
                });
            }
            (said, why)
        }
        Ok(None) => (
            format!("stopped after {} with no output", git::seconds(silence)),
            Some(format!(
                "{name} printed nothing for {} and was stopped",
                git::seconds(silence)
            )),
        ),
        Err(error) => (
            format!("could not run it: {error}"),
            Some(format!("{name} could not run: {error}")),
        ),
    };
    // The log and the reason (which Nexus shows the project) never hold a secret the script printed.
    let said = secrets.redact(&said);
    let mut why = why.map(|why| secrets.redact(&why));
    // What left its process group (`setsid`, a double fork) still carries the run's mark: it ends too.
    end_marked(&run_id);
    timed.step("the script and the end of its processes");
    // While one of the script's processes may live, nothing here touches the clones: they stay the setup user's, and
    // their history stays held.
    if let Err(error) = ended {
        report.failure = None;
        let why = format!("{name} ended, but its processes could not be stopped: {error}");
        eprintln!("nexus-workbench: {why} in {}", dest.display());
        if let Err(error) = write_log(&home.join(SETUP_LOG), &format!("failed\n{why}\n{said}")) {
            eprintln!("nexus-workbench: could not write the setup log: {error}");
        }
        return Err(format!("{why}. Its output is in ~/{SETUP_LOG}."));
    }
    // Not before: a process that lives keeps to its own ports.
    #[cfg(target_os = "linux")]
    if hidden {
        crate::setup_user::ports::open();
    }
    // The clone goes back to the host's user before git reads its config as that user. Until it does, the setup has
    // not ended: a clone left the setup user's is never the agent's.
    #[cfg(target_os = "linux")]
    if separate
        && in_clones
        // Every clone is taken back, also after one that fails: the first failure is told.
        && let Some(error) = repos.iter().fold(None, |first: Option<String>, repo| {
            let failed = crate::setup_user::take_back(repo).err();
            first.or(failed)
        })
    {
        report.failure = None;
        let why = format!("{name} ended, but its clone could not be taken back from its user: {error}");
        eprintln!("nexus-workbench: {why} in {}", dest.display());
        if let Err(error) = write_log(&home.join(SETUP_LOG), &format!("failed\n{why}\n{said}")) {
            eprintln!("nexus-workbench: could not write the setup log: {error}");
        }
        return Err(format!("{why}. Its output is in ~/{SETUP_LOG}."));
    }
    // Whether the clones may hold what the script made.
    #[cfg(target_os = "linux")]
    let mut arrived = in_clones;
    #[cfg(not(target_os = "linux"))]
    let arrived = in_clones;
    #[cfg(target_os = "linux")]
    // What a script that failed made is thrown away: the next run starts from the clones as they were. Behind an agent
    // there is no next run, and it gets what there is.
    if let Some(copies) = copies.filter(|_| why.is_none() || hidden) {
        // Noted only now: until here the script reached no clone.
        let delivered = note_resume().and_then(|()| {
            arrived = true;
            deliver_copies(&copies, path, secrets)
        });
        match delivered {
            Ok(changes) => report.changes = changes,
            Err(error) => {
                report.failure = None;
                why = Some(format!(
                    "{name} ended, but what it made could not be moved into the folder: {error}"
                ));
            }
        }
    }
    timed.step("what it made");
    let said = match arrived.then(|| resume_author::after_setup(home, dest)) {
        None | Some(Ok(false)) => said,
        Some(Ok(true)) => format!("{said}\n{AGENTS_RESUME}: the setup made or changed it, so Nexus does not run it\n"),
        // The note still says that a setup runs, so the script stays held.
        Some(Err(error)) => {
            eprintln!("nexus-workbench: could not compare {AGENTS_RESUME}: {error}");
            said
        }
    };
    let mut not_kept = Vec::new();
    let mut files = index::Filtered::default();
    let mut broken = Vec::new();
    let mut unclean = Vec::new();
    for (at, (repo, hooks_before)) in used.iter().zip(&hooks_before).enumerate() {
        let TakenOut { mut found, mut clean } = take_out_planted_config(repo, path);
        let hooks = take_out_planted_hooks(repo, hooks_before);
        found.extend(hooks.found);
        clean &= hooks.clean;
        if clean && !found.is_empty() {
            match index::put_back_as_stored(repo, path, differed[at].as_ref()) {
                Some(done) => {
                    // git wrote files here: the clone is still as it was found clean.
                    if done.put_back {
                        let nothing = TakenOut::of(Vec::new(), true);
                        clean = take_out_planted_config(repo, path) == nothing
                            && take_out_planted_hooks(repo, hooks_before) == nothing;
                    }
                    files.put_back |= done.put_back;
                    files.left |= done.left;
                }
                None => clean = false,
            }
        }
        // Only a clone with nothing of the setup's left in it fetches its history as the host's user.
        if clean {
            release_history(repo);
        } else {
            eprintln!(
                "nexus-workbench: clone {}: the setup's config or hooks could not all be taken out, so its history \
                 is not fetched",
                repo.display()
            );
        }
        let name = repo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut entries = Vec::new();
        for entry in found {
            let odd = leftovers::breaks_the_clone(&entry);
            // A key can hold a URL, and that a secret.
            let entry = secrets.redact(&entry);
            let entry = if at == 0 { entry } else { format!("{name}: {entry}") };
            if !clean {
                entries.push(entry);
            } else if odd {
                broken.push(entry);
            } else {
                not_kept.push(entry);
            }
        }
        if !clean {
            unclean.push(if entries.is_empty() { name } else { entries.join(", ") });
        }
    }
    let said = if not_kept.is_empty() {
        said
    } else {
        leftovers::below_first_line(&said, &leftovers::note(&not_kept, &files))
    };
    let said = if broken.is_empty() {
        said
    } else {
        report.failure = None;
        let changed = format!(
            "{name} changed the repository's git folder ({}); those entries were removed",
            broken.join(", ")
        );
        let said = format!("failed\n{changed}\n{said}");
        why = Some(changed);
        said
    };
    // An agent never starts in a clone that git may read something of the setup's in.
    let said = if unclean.is_empty() {
        said
    } else {
        report.failure = None;
        let left = format!(
            "{name} left a git folder that Nexus could not check or clean ({})",
            unclean.join(", ")
        );
        let said = format!("failed\n{left}\n{said}");
        why = Some(why.map_or_else(|| left.clone(), |why| format!("{why}. {left}")));
        said
    };
    #[cfg(target_os = "linux")]
    let said = if taken_out.is_empty() {
        said
    } else {
        leftovers::below_first_line(&said, &secrets.redact(&leftovers::taken_out_before(&taken_out)))
    };
    let log = home.join(SETUP_LOG);
    if let Err(error) = write_log(&log, &said) {
        eprintln!("nexus-workbench: could not write {}: {error}", log.display());
    }
    match why {
        None => Ok(()),
        Some(why) => {
            eprintln!("nexus-workbench: {} in {}: {why}", name, dest.display());
            Err(format!("{why}. Its output is in ~/{SETUP_LOG}."))
        }
    }
}

/// Whether each of `repos` is clean, after what a clone does not have went. An earlier run may have ended in the clones
/// and left one that is not: the setup then runs in them again, which cleans them or fails. A clean one may fetch its
/// history. `taken_out` gets what went.
#[cfg(target_os = "linux")]
fn all_clean(repos: &[&Path], path: &str, taken_out: &mut Vec<String>) -> bool {
    let mut clean = true;
    for TakenOut { found, clean: whole } in side_by_side(repos, |repo| take_out_planted_config(repo, path)) {
        taken_out.extend(found);
        clean &= whole;
    }
    if clean {
        repos.iter().for_each(|repo| release_history(repo));
    }
    clean
}

/// Most repositories that are worked on at once.
const AT_ONCE: usize = 4;

/// What `one` answers for each of `all`, in their order, with some of them at once.
fn side_by_side<T: Sync, R: Send>(all: &[T], one: impl Fn(&T) -> R + Sync) -> Vec<R> {
    some_at_once(AT_ONCE, all, one)
}

/// [`side_by_side`] with `most` of them at once.
fn some_at_once<T: Sync, R: Send>(most: usize, all: &[T], one: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if all.len() < 2 {
        return all.iter().map(one).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = all.get(at) else { return done };
            done.push((at, one(item)));
        }
    };
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..most.min(all.len())).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, answer)| answer).collect()
}

/// Logs how long each step of a setup took.
struct Timed(Instant);

impl Timed {
    fn start() -> Timed {
        Timed(Instant::now())
    }

    /// `what` ended: it took the time since the step before it.
    fn step(&mut self, what: &str) {
        eprintln!(
            "nexus-workbench: setup: {what} took {} ms",
            self.0.elapsed().as_millis()
        );
        self.0 = Instant::now();
    }
}

/// Whether the Nexus default script has nothing to do in `repos`, so that no run is needed. They are looked at as before
/// a run: what an earlier one left there goes, and one that is not clean needs the run, which says so.
fn nothing_to_install(repos: &[&Path], home: &Path, path: &str) -> bool {
    let locked = |repo: &&Path| {
        let mut files = crate::default_setup::LOCKFILES.iter();
        files.any(|file| std::fs::symlink_metadata(repo.join(file)).is_ok())
    };
    if repos.iter().any(locked)
        || !side_by_side(repos, |repo| take_out_planted_config(repo, path))
            .iter()
            .all(|out| *out == TakenOut::of(Vec::new(), true))
    {
        return false;
    }
    let noted = resume_author::before_setup(home, repos[0]).and_then(|()| resume_author::after_setup(home, repos[0]));
    if noted.is_err() {
        return false;
    }
    repos.iter().for_each(|repo| release_history(repo));
    if let Err(error) = write_log(
        &home.join(SETUP_LOG),
        "done\nNo repository has a lock file: nothing to install.\n",
    ) {
        eprintln!("nexus-workbench: could not write the setup log: {error}");
    }
    true
}

/// Where a run's layers and copies are kept while the home folder is on FUSE: on the machine's disk from its start.
#[cfg(target_os = "linux")]
const OUTSIDE: &str = "/var/tmp";

/// Whether a process serves the files at `path` (FUSE). A cloud machine's home folder starts like that, and its disk comes
/// in its place later.
#[cfg(target_os = "linux")]
fn on_fuse(path: &Path) -> bool {
    // `FUSE_SUPER_MAGIC` of the kernel.
    rustix::fs::statfs(path).is_ok_and(|disk| disk.f_type == 0x6573_5546)
}

/// The run's own layers over `repos`, where the machine can have them, handed to its user. On FUSE they read the clones
/// in the folder below the home folder.
#[cfg(target_os = "linux")]
fn setup_layers(home: &Path, run_id: &str, repos: &[&Path], path: &str) -> Result<setup_copy::Copies, String> {
    let how = if repos.iter().any(|repo| on_fuse(repo)) {
        setup_copy::How::Below(Path::new(OUTSIDE))
    } else {
        setup_copy::How::Layer
    };
    let copies = setup_copy::Copies::make(home, run_id, repos, how, path).map_err(|error| error.to_string())?;
    for repo in &copies.repos {
        crate::setup_user::hand_over(&repo.written())?;
    }
    crate::setup_user::can_mount(&setup_mounts(&copies), false)?;
    Ok(copies)
}

/// `why` for the log, with nothing in it that names a file or a folder.
#[cfg(target_os = "linux")]
fn without_paths(why: &str) -> String {
    let words = why
        .split_whitespace()
        .map(|word| if word.contains('/') { "…" } else { word });
    words.collect::<Vec<_>>().join(" ")
}

/// The run's own copies of `repos`, handed to its user: layers, but for a run beside an agent. None where the machine
/// cannot give them (a full disk, no private mounts): the setup then runs in the clones, as it did before there were
/// copies. With `hide`, also whether the run is kept from the host's processes and from others' local ports, with a
/// limit on its memory: an agent may work beside it
/// only then. With `began`, the copies are the repositories as they were then, and there is no run without all of that.
#[cfg(target_os = "linux")]
fn setup_copies(
    home: &Path,
    run_id: &str,
    repos: &[&Path],
    hide: bool,
    began: Option<&[Began]>,
    path: &str,
) -> Option<(setup_copy::Copies, bool)> {
    let hide = hide || began.is_some();
    // A host that was killed leaves its copies. Its script ended before this run ([`end_earlier_run`]).
    setup_copy::clear_left(home, Path::new(OUTSIDE));
    if !hide {
        match setup_layers(home, run_id, repos, path) {
            Ok(layers) => {
                let below = layers.repos.iter().any(|repo| repo.below.is_some());
                eprintln!(
                    "nexus-workbench: setup: works in a layer on {}",
                    if below {
                        "the disk below the home folder"
                    } else {
                        "the home folder's disk"
                    }
                );
                return Some((layers, false));
            }
            Err(why) => eprintln!(
                "nexus-workbench: setup: works in a copy, no layer: {}",
                without_paths(&why)
            ),
        }
    }
    let started = Instant::now();
    // Asked before anything is copied, with each clone over itself.
    let own: Vec<_> = repos
        .iter()
        .map(|repo| crate::setup_user::Mount {
            copy: repo.to_path_buf(),
            clone: repo.to_path_buf(),
            layer: false,
            below: None,
        })
        .collect();
    let hidden = hide
        && crate::setup_user::can_mount(&own, true)
            .and_then(|()| crate::setup_user::can_group(true))
            .inspect_err(|why| eprintln!("nexus-workbench: setup: it cannot run beside an agent: {why}"))
            .is_ok();
    if began.is_some() && !hidden {
        return None;
    }
    let made = if hidden {
        Ok(())
    } else {
        crate::setup_user::can_mount(&own, false)
    };
    let make = |how| setup_copy::Copies::make(home, run_id, repos, how, path).map_err(|error| error.to_string());
    let made = made
        .and_then(|()| match began {
            Some(began) => make(setup_copy::How::Began(began)),
            // The agent waits for these, and each file takes a while through FUSE.
            None if hide && repos.iter().any(|repo| on_fuse(repo)) => {
                make(setup_copy::How::CopyBelow(Path::new(OUTSIDE))).or_else(|why| {
                    let why = without_paths(&why);
                    eprintln!("nexus-workbench: setup: copies through the home folder: {why}");
                    make(setup_copy::How::Copy)
                })
            }
            None => make(setup_copy::How::Copy),
        })
        .and_then(|copies| {
            side_by_side(&copies.repos, |repo| crate::setup_user::hand_over(&repo.copy))
                .into_iter()
                .collect::<Result<(), _>>()?;
            Ok(copies)
        });
    match made {
        Ok(copies) => {
            eprintln!(
                "nexus-workbench: setup: {} repositories copied in {} ms",
                repos.len(),
                started.elapsed().as_millis()
            );
            // Last, so that no rule stays when the copies fail.
            let hidden = hidden
                && crate::setup_user::ports::close()
                    .inspect_err(|why| {
                        eprintln!("nexus-workbench: setup: its ports could not be kept apart ({why}); the agent waits")
                    })
                    .is_ok();
            Some((copies, hidden))
        }
        Err(why) => {
            eprintln!("nexus-workbench: setup: no copy of its own ({why})");
            None
        }
    }
}

#[cfg(target_os = "linux")]
fn setup_mounts(copies: &setup_copy::Copies) -> Vec<crate::setup_user::Mount> {
    copies
        .repos
        .iter()
        .map(|repo| crate::setup_user::Mount {
            copy: repo.copy.clone(),
            clone: repo.clone.clone(),
            layer: repo.layer,
            below: repo.below.clone(),
        })
        .collect()
}

/// Moves what the script made into the clones ([`setup_copy::Copies::deliver`]), and answers what they did not get. The
/// difference is told in a message, so it holds no secret the script wrote; only the host's user may read the patch.
#[cfg(target_os = "linux")]
fn deliver_copies(
    copies: &setup_copy::Copies,
    path: &str,
    secrets: &Secrets,
) -> Result<Option<crate::cloud_setup::Changes>, String> {
    let started = Instant::now();
    side_by_side(&copies.repos, |repo| crate::setup_user::take_back(&repo.written()))
        .into_iter()
        .collect::<Result<(), _>>()?;
    let changes = copies.deliver(path, secrets);
    eprintln!(
        "nexus-workbench: setup: what it made was moved in {} ms",
        started.elapsed().as_millis()
    );
    Ok((!changes.is_empty()).then_some(changes))
}

/// Keep both complete streams up to the capture limit enforced by the command runner. The report goes to Gateway,
/// where the project sees it, so neither stream holds a secret the script printed.
fn setup_report_output(output: git::Ran, secrets: &Secrets) -> Option<crate::cloud_setup::ReportOutput> {
    output.complete.then(|| crate::cloud_setup::ReportOutput {
        stdout: secrets.redact(&output.stdout),
        stderr: secrets.redact(&output.stderr),
    })
}

#[cfg(test)]
#[test]
fn setup_report_keeps_complete_output_and_omits_partial_capture() {
    let stdout = "x".repeat(git::OUTPUT_CAP);
    let stderr = "fake-setup-token\nnext line".to_string();
    let none = Secrets::default();
    let reported = setup_report_output(
        git::Ran {
            success: false,
            stdout: stdout.clone(),
            stderr: stderr.clone(),
            complete: true,
        },
        &none,
    )
    .expect("complete capture");
    assert_eq!(reported.stdout, stdout);
    assert_eq!(reported.stderr, stderr);
    assert!(
        setup_report_output(
            git::Ran {
                success: false,
                stdout,
                stderr,
                complete: false,
            },
            &none,
        )
        .is_none()
    );
}

#[cfg(test)]
#[test]
fn setup_report_never_holds_a_secret_the_script_printed() {
    let secrets = Secrets::new([("NPM_TOKEN".to_string(), "npm-secret-value".to_string())]);
    let reported = setup_report_output(
        git::Ran {
            success: false,
            stdout: "token is npm-secret-value\n".into(),
            stderr: "auth npm-secret-value failed\n".into(),
            complete: true,
        },
        &secrets,
    )
    .expect("complete capture");
    assert_eq!(reported.stdout, "token is [secret]\n");
    assert_eq!(reported.stderr, "auth [secret] failed\n");
}

/// Runs `.agents/resume` as the host user from `dest` for at most `limit`.
/// Uses the supplied host environment and GitHub keys from `agent.env`, with agent plan sign-ins excluded.
/// Returns `Ok` if the hook succeeds or is absent, and reports failures in the status line.
/// A hook that the setup script made or changed does not run ([`resume_author`]).
/// Writes hook output to [`AGENTS_RESUME_LOG`] and stops its remaining processes when it ends.
/// The project's `secrets` whose names `env` lacks are added; its log and failure never show one.
pub fn run_agents_resume(
    dest: &Path,
    home: &Path,
    env: &[(String, String)],
    secrets: &Secrets,
    limit: Duration,
) -> Result<(), String> {
    let script = dest.join(AGENTS_RESUME);
    if !executable(&script) {
        return Ok(());
    }
    if let Some(why) = resume_author::held(home, dest) {
        eprintln!("nexus-workbench: {why}: {}", dest.display());
        return Err(format!("{why}."));
    }
    let added = secrets.absent_from(|name| env.iter().any(|(have, _)| have == name));
    let run_id = format!(
        "resume-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let mut command = process::command(&script);
    command
        .current_dir(dest)
        .env_clear()
        .envs(env.iter().cloned())
        .envs(added)
        .env(SETUP_RUN_VAR, &run_id);
    let (said, why) = match git::output_ending_all(command, limit) {
        Ok(Some(out)) if out.success => (format!("done\n{}{}", out.stdout, out.stderr), None),
        Ok(Some(out)) => {
            let last = format!("{}\n{}", out.stdout, out.stderr)
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .map(|line| format!(": {}", line.chars().take(200).collect::<String>()))
                .unwrap_or_default();
            (
                format!("failed\n{}{}", out.stdout, out.stderr),
                Some(format!("{AGENTS_RESUME} failed{last}")),
            )
        }
        Ok(None) => (
            format!("stopped after {}", git::seconds(limit)),
            Some(format!(
                "{AGENTS_RESUME} did not finish within {} and was stopped",
                git::seconds(limit)
            )),
        ),
        Err(error) => (
            format!("could not run it: {error}"),
            Some(format!("{AGENTS_RESUME} could not run: {error}")),
        ),
    };
    end_marked(&run_id);
    let (said, why) = (secrets.redact(&said), why.map(|why| secrets.redact(&why)));
    let log = home.join(AGENTS_RESUME_LOG);
    if let Err(error) = write_log(&log, &said) {
        eprintln!("nexus-workbench: could not write {}: {error}", log.display());
    }
    match why {
        None => Ok(()),
        Some(why) => {
            eprintln!("nexus-workbench: {why} in {}", dest.display());
            Err(format!("{why}. Its output is in ~/{AGENTS_RESUME_LOG}."))
        }
    }
}

/// Writes what a repository script printed to `log`, which only the person may read (its folder made 0700, the file
/// 0600, written through a temporary file so a link planted at `log` is replaced, not followed): the output can hold
/// secrets from the script's environment.
fn write_log(log: &Path, said: &str) -> std::io::Result<()> {
    if let Some(folder) = log.parent() {
        crate::private_fs::create_dir_all(folder)?;
    }
    crate::private_fs::write(log, said.as_bytes())
}

/// The variable that marks every process of one setup run.
const SETUP_RUN_VAR: &str = "NEXUS_SETUP_RUN";

/// Ends every process still carrying the mark of setup run `id` in its environment, wherever its session or group is.
/// Limit: a child that drops the mark (`env -u`, `env -i`) escapes this. A cloud machine's setup runs as its own user
/// ([`crate::setup_user`]), whose processes all end however they left.
#[cfg(unix)]
fn end_marked(id: &str) {
    crate::run_mark::end_marked(SETUP_RUN_VAR, id, None);
}

#[cfg(not(unix))]
fn end_marked(_id: &str) {}

/// The repository config keys a clone, git itself or a usual setup writes, and that name no program for git to run and
/// no place for it to sign in to. Any other key is [`planted_key`]. `git sparse-checkout` writes
/// `extensions.worktreeconfig` to the repository's config and keeps its own state (`core.sparsecheckout`,
/// `core.sparsecheckoutcone`) in `config.worktree`, which [`take_out_planted_config`] scans with the same rules.
const EXPECTED_KEYS: &[&str] = &[
    "core.repositoryformatversion",
    "core.filemode",
    "core.bare",
    "core.logallrefupdates",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "core.autocrlf",
    "core.eol",
    "core.safecrlf",
    "core.longpaths",
    "core.quotepath",
    "core.sparsecheckout",
    "core.sparsecheckoutcone",
    "core.untrackedcache",
    "core.splitindex",
    "core.preloadindex",
    "core.checkstat",
    "core.trustctime",
    "core.commitgraph",
    "core.multipackindex",
    "extensions.objectformat",
    "extensions.partialclone",
    "extensions.refstorage",
    "extensions.preciousobjects",
    "extensions.worktreeconfig",
    "user.name",
    "user.email",
    "init.defaultbranch",
    "pull.rebase",
    "pull.ff",
    "push.default",
    "push.autosetupremote",
    "fetch.prune",
    "fetch.prunetags",
    "fetch.writecommitgraph",
    "rebase.autostash",
    "rebase.autosquash",
    "rebase.updaterefs",
    "merge.ff",
    "merge.conflictstyle",
    "rerere.enabled",
    "status.showuntrackedfiles",
    "diff.renames",
    "diff.algorithm",
    "diff.colormoved",
    "blame.ignorerevsfile",
    "color.ui",
    "gc.auto",
    "gc.autodetach",
    "index.version",
    "feature.manyfiles",
    "lfs.repositoryformatversion",
];

/// Whether a repository config key is not one a clone or a usual setup writes ([`EXPECTED_KEYS`], and the safe keys of a
/// remote, a branch or a submodule): anything else may name something git would run (`alias.*`, `core.fsmonitor`,
/// `diff.<driver>.textconv`, `remote.<name>.uploadpack`, ...) or a place it would sign in to, so it counts as planted.
fn planted_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    if EXPECTED_KEYS.contains(&key.as_str()) {
        return false;
    }
    // `<section>.<subsection>.<name>`: the subsection (a remote's or branch's name) may itself hold dots.
    let safe = |section: &str, names: &[&str]| {
        key.strip_prefix(section)
            .and_then(|rest| rest.rsplit_once('.'))
            .is_some_and(|(subsection, name)| !subsection.is_empty() && names.contains(&name))
    };
    !(safe(
        "remote.",
        &[
            "url",
            "pushurl",
            "fetch",
            "push",
            "tagopt",
            "prune",
            "prunetags",
            "promisor",
            "partialclonefilter",
            "mirror",
        ],
    ) || safe(
        "branch.",
        &[
            "remote",
            "merge",
            "rebase",
            "pushremote",
            "description",
            "gh-merge-base",
            "vscode-merge-base",
        ],
    ) || safe("submodule.", &["url", "active", "branch", "shallow"]))
}

/// The line in [`SETUP_LOG`] of a setup that ran a second time.
const BEGAN_AGAIN: &str = "The setup script began again: its earlier run did not end.";

/// Says in the setup's log, below how the run went, that the script began again.
pub(crate) fn log_began_again(home: &Path) {
    let log = home.join(SETUP_LOG);
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    if let Err(error) = write_log(&log, &leftovers::below_first_line(&said, BEGAN_AGAIN)) {
        eprintln!("nexus-workbench: could not write {}: {error}", log.display());
    }
}

/// Under the home folder: where clones go that a cut setup left with a git folder unlike a clone's.
#[cfg(target_os = "linux")]
const SET_ASIDE: &str = "set-aside";

/// What [`take_back_after_cut_setup`] made of the clones.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) enum TakenBack {
    /// They are the host's again and like a fresh clone's: the setup can run in them.
    Ready,
    /// They were moved, and nothing is left in their place. Why, for the person.
    SetAside(String),
}

/// Before a setup runs again in `repos`, which a run that did not end left with its own user (a crash, a restart, a
/// clone that could not be taken back).
#[cfg(target_os = "linux")]
pub(crate) fn take_back_after_cut_setup(repos: &[PathBuf], home: &Path, path: &str) -> Result<TakenBack, String> {
    take_back_with(repos, home, path, &crate::setup_user::end_all)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn take_back_after_cut_setup(_repos: &[PathBuf], _home: &Path, _path: &str) -> Result<TakenBack, String> {
    Ok(TakenBack::Ready)
}

/// [`take_back_after_cut_setup`], with what ends the setup user's processes.
///
/// - Every process of the setup user ends first. While one is left, the clones stay that user's.
/// - They end once more after the clones are back, so nothing runs while the host looks at the files.
/// - `chown -hR` changes links themselves and enters none.
/// - The hooks folder is made anew, and every git config key that a clone does not have goes.
/// - A clone whose git folder is not like a clone's ([`plain_git_folder`]) is not used: all of them are moved aside
///   whole, and Try again clones them anew. Nothing of them is deleted.
#[cfg(target_os = "linux")]
pub(crate) fn take_back_with(
    repos: &[PathBuf],
    home: &Path,
    path: &str,
    end_all: &dyn Fn() -> Result<(), String>,
) -> Result<TakenBack, String> {
    let there: Vec<&PathBuf> = repos.iter().filter(|repo| is_folder(repo)).collect();
    let end = || end_all().map_err(|why| format!("The setup did not end, and its script could not be stopped: {why}"));
    let back = |why: String| format!("The setup did not end, and the project could not be taken back from it: {why}");
    end()?;
    for repo in &there {
        crate::setup_user::take_back(repo).map_err(back)?;
    }
    end()?;
    if there.iter().any(|repo| crate::setup_user::is_handed_over(repo)) {
        return Err(back("a file changed meanwhile".into()));
    }
    // One that is missing was moved by an earlier try, or the script moved it.
    let clean = repos
        .iter()
        .all(|repo| plain_git_folder(repo) && new_hooks_folder(repo) && take_out_planted_config(repo, path).clean);
    if clean {
        return Ok(TakenBack::Ready);
    }
    let aside = set_aside(&there, home)?;
    let why = format!(
        "The setup did not end, and a git folder it left is not like a clone's, or is missing. The project was moved \
         to {} and nothing of it was deleted. Copy files from there, and do not run git in it. Try again clones the project anew.",
        aside.display()
    );
    if let Err(error) = write_log(&home.join(SETUP_LOG), &format!("failed\n{why}\n")) {
        eprintln!("nexus-workbench: could not write the setup log: {error}");
    }
    Ok(TakenBack::SetAside(why))
}

/// Whether `path` is itself a folder, and no link to one.
pub(crate) fn is_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Moves `repos` whole into a new folder under `home`'s [`SET_ASIDE`], which only the host's user may enter, and answers
/// that folder.
#[cfg(target_os = "linux")]
fn set_aside(repos: &[&PathBuf], home: &Path) -> Result<PathBuf, String> {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let aside = home.join(SET_ASIDE).join(format!("setup-{at}"));
    let failed = |error: std::io::Error| format!("The project could not be moved to {}: {error}", aside.display());
    crate::private_fs::create_dir_all(&home.join(SET_ASIDE)).map_err(failed)?;
    crate::private_fs::restrict_dir(&home.join(SET_ASIDE)).map_err(failed)?;
    crate::private_fs::create_dir(&aside).map_err(failed)?;
    // The primary goes last: while it is there, Try again comes back here.
    for repo in repos.iter().rev() {
        // A folder moves only when its owner may write in it.
        open_folder(repo).map_err(failed)?;
        std::fs::rename(repo, aside.join(repo.file_name().unwrap_or_default())).map_err(failed)?;
    }
    Ok(aside)
}

/// Puts an empty hooks folder in place of `repo`'s, as nobody's hooks are there before the first run ends. Whether it
/// did.
#[cfg(target_os = "linux")]
fn new_hooks_folder(repo: &Path) -> bool {
    let hooks = repo.join(".git").join("hooks");
    let made =
        crate::setup_user::remove(&hooks).and_then(|()| std::fs::create_dir(&hooks).map_err(|error| error.to_string()));
    if let Err(error) = &made {
        eprintln!("nexus-workbench: could not make {} anew: {error}", hooks.display());
    }
    made.is_ok()
}

/// The largest hook or config that is read: far more than any clone has.
const LONGEST: u64 = 1 << 20;

/// Whether `repo` has a git folder of its own, like a fresh clone's: only files and folders, all of them readable, a
/// short config that includes no other file, and no part of a shared git folder or a worktree.
#[cfg(target_os = "linux")]
fn plain_git_folder(repo: &Path) -> bool {
    let git_dir = repo.join(".git");
    let there = |name: &str| std::fs::symlink_metadata(git_dir.join(name)).is_ok();
    if !is_folder(&git_dir) || ["commondir", "config.worktree", "worktrees"].into_iter().any(there) {
        return false;
    }
    let odd = odd_entries(&git_dir);
    let short = |name: &str| {
        let file = git_dir.join(name);
        std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= LONGEST)
            && std::fs::read(&file)
                .is_ok_and(|text| !String::from_utf8_lossy(&text).to_ascii_lowercase().contains("[include"))
    };
    odd.clean && odd.found.is_empty() && short("config") && short("HEAD")
}

/// What in `git_dir` is neither a file nor a folder, or points git at another git folder ([`shares_a_git_folder`]).
/// Links are not entered. `clean` is false when a folder could not be
/// read. The entries of the hooks folder are left to [`take_out_planted_hooks`].
struct Odd {
    found: Vec<PathBuf>,
    clean: bool,
}

fn odd_entries(git_dir: &Path) -> Odd {
    let hooks = git_dir.join("hooks");
    let mut odd = Odd {
        found: Vec::new(),
        clean: true,
    };
    let mut folders = vec![git_dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = open_folder(&folder).and_then(|()| std::fs::read_dir(&folder));
        let entries = match entries {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("nexus-workbench: could not read {}: {error}", folder.display());
                odd.clean = false;
                continue;
            }
        };
        for entry in entries {
            let Ok((path, kind)) = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?))) else {
                odd.clean = false;
                continue;
            };
            if kind.is_dir() {
                folders.push(path);
            } else if !kind.is_file() && folder != hooks && path != hooks
                || kind.is_file() && shares_a_git_folder(git_dir, &path)
            {
                odd.found.push(path);
            }
        }
    }
    odd
}

/// Whether the file `path` in `git_dir` makes git read its config and hooks from another git folder. Git looks for a
/// `commondir` in the git folder itself, in a submodule's and in a worktree's. Only a worktree has one, and it names the
/// folder that the worktree is of.
fn shares_a_git_folder(git_dir: &Path, path: &Path) -> bool {
    const OWN: &str = "../..";
    if path.file_name().is_none_or(|name| name != "commondir") {
        return false;
    }
    let Some(folder) = path.parent().filter(|folder| *folder != git_dir) else {
        return true;
    };
    if !["worktrees", "modules"]
        .iter()
        .any(|name| folder.starts_with(git_dir.join(name)))
    {
        return false;
    }
    let worktree = folder
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "worktrees");
    let own = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.len() <= OWN.len() as u64 + 2)
        && std::fs::read_to_string(path).is_ok_and(|text| text.trim_end() == OWN);
    !(worktree && own)
}

/// How long git may take to say something about a clone that a setup worked in.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

/// What git answers to `args` in `dest`, whole. None when it fails, or does not answer within `limit`: a config can name
/// a file that never ends.
fn asked<A: AsRef<std::ffi::OsStr>>(dest: &Path, path: &str, args: &[A], limit: Duration) -> Option<String> {
    let mut command = git_command(path, false, None);
    command.arg("-C").arg(dest).args(args);
    let out = git::output_within(command, limit).ok().flatten()?;
    (out.success && out.complete).then_some(out.stdout)
}

/// Whether git itself takes `dest`'s config and hooks from `dest`'s own git folder. It does in every clone.
fn uses_its_own_git_folder(dest: &Path, path: &str) -> bool {
    let Some(said) = asked(dest, path, &["rev-parse", "--git-common-dir"], ANSWERS_WITHIN) else {
        return false;
    };
    let said = dest.join(said.trim_end_matches(['\r', '\n']));
    match (said.canonicalize(), dest.join(".git").canonicalize()) {
        (Ok(said), Ok(own)) => said == own,
        _ => false,
    }
}

/// Lets the owner of `folder`, which is no link, list and change it.
#[cfg(unix)]
fn open_folder(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::symlink_metadata(folder)?.permissions().mode() & 0o7777;
    if mode & 0o700 == 0o700 {
        return Ok(());
    }
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode | 0o700))
}

#[cfg(not(unix))]
fn open_folder(_folder: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Removes what in `dest`'s git folder no clone has ([`odd_entries`]), and says which. What a link points at stays as it
/// is.
fn take_out_odd_entries(dest: &Path) -> TakenOut {
    /// The most entries that are named.
    const NAMED: usize = 10;
    let mut odd = odd_entries(&dest.join(".git"));
    odd.found.sort();
    for path in &odd.found {
        if let Err(error) = std::fs::remove_file(path) {
            eprintln!("nexus-workbench: could not take out {}: {error}", path.display());
            odd.clean = false;
        }
    }
    let name = |path: &PathBuf| {
        let inside = path.strip_prefix(dest).unwrap_or(path);
        format!("link {}", inside.display())
    };
    TakenOut::of(odd.found.iter().take(NAMED).map(name).collect(), odd.clean)
}

/// Stands for the bytes of a hook that cannot be read, or is longer than [`LONGEST`]. It is equal to no hook.
const UNREAD: &[u8] = b"<unread>";

/// The files in `dest`'s `.git/hooks`, by name, with their bytes (a link's target, as bytes). Git's own `*.sample`
/// files never run and are left out.
fn hooks_of(dest: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let Ok(entries) = std::fs::read_dir(dest.join(".git").join("hooks")) else {
        return Default::default();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".sample") {
                return None;
            }
            let path = entry.path();
            let bytes = match std::fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    std::fs::read_link(&path).map(|to| to.into_os_string().into_encoded_bytes())
                }
                Ok(meta) if meta.is_file() && meta.len() <= LONGEST => std::fs::read(&path),
                Ok(meta) if meta.is_dir() => Ok(b"<folder>".to_vec()),
                // Too long, or a pipe: never opened.
                Ok(_) => Ok(UNREAD.to_vec()),
                Err(error) => Err(error),
            };
            Some((name, bytes.unwrap_or_else(|_| UNREAD.to_vec())))
        })
        .collect()
}

/// Takes out each hook a setup that ran as its own user added to `dest`'s `.git/hooks`, or changed, against `before`
/// ([`hooks_of`] before the run), and says which (`hook <name>`). Git would run them later as the host's user, with
/// the person's credentials, on a commit or a checkout. An added one is removed; a changed one gets its old bytes back.
fn take_out_planted_hooks(dest: &Path, before: &std::collections::BTreeMap<String, Vec<u8>>) -> TakenOut {
    let git_dir = dest.join(".git");
    let hooks = git_dir.join("hooks");
    // A setup that swaps `.git` or `.git/hooks` for a link would point the walk below at a folder the host's user
    // owns, where every file would count as planted and be removed. Neither link is followed. A linked `.git` is
    // only reported; a linked hooks folder is replaced by a real one holding the hooks from before.
    let is_link = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if is_link(&git_dir) {
        return TakenOut::of(vec!["link .git".to_string()], false);
    }
    if is_link(&hooks) {
        let replaced = std::fs::remove_file(&hooks)
            .and_then(|()| std::fs::create_dir(&hooks))
            .and_then(|()| {
                before
                    .iter()
                    .filter(|(_, bytes)| bytes.as_slice() != b"<folder>" && bytes.as_slice() != UNREAD)
                    .try_for_each(|(name, bytes)| {
                        let path = hooks.join(name);
                        std::fs::write(&path, bytes).and_then(|()| executable_hook(&path))
                    })
            });
        if let Err(error) = &replaced {
            eprintln!(
                "nexus-workbench: could not replace the linked hooks folder in {}: {error}",
                dest.display()
            );
        }
        return TakenOut::of(vec!["link .git/hooks".to_string()], replaced.is_ok());
    }
    let mut planted = Vec::new();
    let mut clean = true;
    // A folder that cannot be listed may hold any hook.
    if let Err(error) = std::fs::read_dir(&hooks)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("nexus-workbench: could not read {}: {error}", hooks.display());
        return TakenOut::of(vec!["unread .git/hooks".to_string()], false);
    }
    for (name, bytes) in hooks_of(dest) {
        if before.get(&name) == Some(&bytes) && bytes.as_slice() != UNREAD {
            continue;
        }
        let path = hooks.join(&name);
        let removed = match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
            _ => std::fs::remove_file(&path),
        };
        let restored = removed.and_then(|()| match before.get(&name) {
            Some(old) if old.as_slice() != b"<folder>" && old.as_slice() != UNREAD => {
                std::fs::write(&path, old).and_then(|()| executable_hook(&path))
            }
            _ => Ok(()),
        });
        if let Err(error) = restored {
            clean = false;
            eprintln!(
                "nexus-workbench: could not take out the hook {name} in {}: {error}",
                dest.display()
            );
        }
        planted.push(format!("hook {name}"));
    }
    TakenOut::of(planted, clean)
}

#[cfg(unix)]
fn executable_hook(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn executable_hook(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Removes from `dest`'s own git config every key a setup planted ([`planted_key`]: anything but what a clone or a
/// usual setup writes, so `credential.*`, `core.fsmonitor`, `alias.*`, `url.*`, `diff.<driver>.textconv` and the like),
/// and says which keys. A fresh clone has none of them. The repository's config and each worktree's `config.worktree`
/// (git reads it once `extensions.worktreeconfig` is set) are scanned alike. First everything in the git folder that no
/// clone has goes ([`take_out_odd_entries`]). While some of it is left, or git uses another git folder, no config is read
/// or changed. Last, git checks every path in the index ([`index::has_only_paths_git_takes`]): a clone with one that it
/// refuses is not clean.
fn take_out_planted_config(dest: &Path, path: &str) -> TakenOut {
    let git_dir = dest.join(".git");
    if !is_folder(&git_dir) {
        return TakenOut::of(Vec::new(), false);
    }
    let odd = take_out_odd_entries(dest);
    if !odd.clean || !uses_its_own_git_folder(dest, path) {
        return TakenOut::of(odd.found, false);
    }
    let mut worktree_configs = vec![git_dir.join("config.worktree")];
    if let Ok(entries) = std::fs::read_dir(git_dir.join("worktrees")) {
        worktree_configs.extend(entries.flatten().map(|entry| entry.path().join("config.worktree")));
    }
    let mut sources: Vec<Vec<std::ffi::OsString>> = vec![vec!["--local".into()]];
    sources.extend(
        worktree_configs
            .into_iter()
            .filter(|file| file.is_file())
            .map(|file| vec!["--file".into(), file.into_os_string()]),
    );
    let mut planted = odd.found;
    let mut clean = true;
    for source in &sources {
        let mut list: Vec<std::ffi::OsString> = vec!["config".into()];
        list.extend(source.iter().cloned());
        list.extend(["--list".into(), "--name-only".into()]);
        let planted_keys = || {
            let said = asked(dest, path, &list, ANSWERS_WITHIN)?;
            let keys = said.lines().filter(|key| planted_key(key)).map(str::to_string);
            Some(keys.collect::<std::collections::BTreeSet<_>>())
        };
        // Unread, the config may still hold what the setup planted.
        let Some(keys) = planted_keys() else {
            clean = false;
            continue;
        };
        for key in &keys {
            let mut command = git_command(path, false, None);
            command
                .arg("-C")
                .arg(dest)
                .arg("config")
                .args(source)
                .args(["--unset-all", key])
                .stdin(Stdio::null());
            if !command.output().is_ok_and(|out| out.status.success()) {
                clean = false;
                eprintln!(
                    "nexus-workbench: could not take {key} out of {}'s git config",
                    dest.display()
                );
            }
        }
        // git's own word that none is left.
        clean &= keys.is_empty() || planted_keys().is_some_and(|left| left.is_empty());
        planted.extend(keys);
    }
    planted.sort();
    planted.dedup();
    clean = clean && index::has_only_paths_git_takes(dest, path);
    TakenOut::of(planted, clean)
}

/// What a setup planted in a clone ([`take_out_planted_config`], [`take_out_planted_hooks`]), and whether all of it
/// was taken out.
#[derive(Debug, PartialEq)]
struct TakenOut {
    found: Vec<String>,
    clean: bool,
}

impl TakenOut {
    fn of(found: Vec<String>, clean: bool) -> Self {
        Self { found, clean }
    }
}

/// Whether `dest` has an `.agents/resume` to run.
pub(crate) fn has_agents_resume(dest: &Path) -> bool {
    executable(&dest.join(AGENTS_RESUME))
}

/// Whether `file` is a file someone may run.
fn executable(file: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        false
    }
}

/// Clones `plan` into `dest` (a [`destination`]), with `path` as git's `PATH`, telling `progress` where it stands. A
/// failed attempt leaves nothing at `dest`.
pub fn clone(plan: &Plan, dest: &Path, path: &str, progress: &dyn Fn(Progress)) -> Result<(), String> {
    clone_within(
        plan,
        dest,
        path,
        STALL_LIMIT,
        None,
        &AtomicBool::new(false),
        None,
        progress,
    )
}

/// [`clone`] made in `staging` and moved to `dest` once whole, so nobody reads half a repository. It signs in through
/// git's configured helper: a repository fetched after a cloud machine's setup, through its push grant.
pub(crate) fn clone_into_place(plan: &Plan, staging: &Path, dest: &Path, path: &str) -> Result<(), String> {
    let stop = AtomicBool::new(false);
    clone_within(plan, staging, path, STALL_LIMIT, None, &stop, Some(dest), &|_| {})
}

/// [`clone`], signed in to GitHub with `auth` instead of the person's GitHub CLI: a cloud machine's own setup at boot.
/// Once `stop` is true, git is killed and the folder goes.
pub fn clone_with(
    plan: &Plan,
    dest: &Path,
    path: &str,
    auth: &GithubAuth,
    stop: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> Result<(), String> {
    clone_within(plan, dest, path, STALL_LIMIT, Some(auth), stop, None, progress)
}

#[allow(clippy::too_many_arguments)]
fn clone_within(
    plan: &Plan,
    dest: &Path,
    path: &str,
    stall: Duration,
    auth: Option<&GithubAuth>,
    stop: &AtomicBool,
    then: Option<&Path>,
    progress: &dyn Fn(Progress),
) -> Result<(), String> {
    let blobless = blobless();
    let branch = plan.branch.as_deref();
    if branch.is_some_and(|branch| !branch_name(branch)) {
        return Err(format!("{:?} is not a branch name.", branch.unwrap_or_default()));
    }
    for (attempt, url) in plan.urls.iter().enumerate() {
        if attempt > 0 {
            progress(Progress::stage("The SSH key was refused: cloning over HTTPS"));
        }
        let github_https = plan.gh && url.starts_with("https://github.com/");
        let failed = match run(
            url,
            branch,
            dest,
            path,
            github_https,
            auth,
            blobless,
            stall,
            stop,
            progress,
        ) {
            Outcome::Done => {
                let dest = match then {
                    Some(to) => {
                        std::fs::rename(dest, to).map_err(|error| {
                            remove_clone(dest);
                            format!("Could not move the clone to {}: {error}", to.display())
                        })?;
                        to
                    }
                    None => dest,
                };
                // A new clone in the folder: a hold an earlier setup left on it is not this clone's.
                release_history(dest);
                if blobless {
                    deepen_in_background(dest.to_path_buf(), path.to_string(), github_https, auth.cloned());
                }
                return Ok(());
            }
            // Another clone took the folder since it was checked: it is that clone's, so it stays.
            Outcome::Failed(said) if said.contains("already exists and is not an empty directory") => {
                return Err(failure(url, &said));
            }
            Outcome::Failed(said) if ssh_refused(&said) && attempt + 1 < plan.urls.len() => None,
            Outcome::Failed(said) => Some(failure(url, &said)),
            Outcome::Stalled => Some(format!(
                "git said nothing for {} while cloning {url}, so the clone was stopped. Check the connection, then \
                 try again.",
                git::seconds(stall)
            )),
            Outcome::Stopped => Some(STOPPED.into()),
            Outcome::NotRun(error) => Some(format!("Could not run git: {error}")),
        };
        remove_clone(dest);
        if let Some(error) = failed {
            return Err(error);
        }
    }
    Err(SOURCE_HELP.into())
}

/// Why a clone that was stopped ([`clone_with`]) did not finish.
const STOPPED: &str = "The clone was stopped.";

/// Removes a clone's folder. A process of a killed git may write in it for a moment more, so it tries again until the
/// folder is gone, at most for two seconds.
pub(crate) fn remove_clone(dest: &Path) {
    for _ in 0..40 {
        let _ = std::fs::remove_dir_all(dest);
        if std::fs::symlink_metadata(dest).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

enum Outcome {
    Done,
    /// What git said (its lines that were not progress).
    Failed(String),
    Stalled,
    Stopped,
    NotRun(std::io::Error),
}

/// One `git clone`. Its stderr is read as it comes: each line (git ends progress lines with `\r`) goes to `progress`
/// when it is progress, and is kept otherwise. Past `stall` without a line, or once `stop` is true, git is killed with
/// what it started.
#[allow(clippy::too_many_arguments)]
fn run(
    url: &str,
    branch: Option<&str>,
    dest: &Path,
    path: &str,
    github_https: bool,
    auth: Option<&GithubAuth>,
    blobless: bool,
    stall: Duration,
    stop: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> Outcome {
    if stop.load(Ordering::SeqCst) {
        return Outcome::Stopped;
    }
    let mut command = git_command(path, github_https, auth);
    command
        .args(clone_args(url, blobless, branch))
        .arg(dest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // Its own process group, so a kill reaches the transport it started (ssh, a credential helper).
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Outcome::NotRun(error),
    };
    let (tx, lines) = mpsc::channel::<String>();
    if let Some(mut pipe) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut bytes = [0u8; 4096];
            let mut line = Vec::new();
            while let Ok(n) = pipe.read(&mut bytes)
                && n > 0
            {
                for &byte in &bytes[..n] {
                    if byte == b'\r' || byte == b'\n' {
                        if !line.is_empty() && tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                            return;
                        }
                        line.clear();
                    } else {
                        line.push(byte);
                    }
                }
            }
            if !line.is_empty() {
                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
            }
        });
    }
    let mut kept: Vec<String> = Vec::new();
    let mut hear = |line: String| match parse_progress(&line) {
        Some(stage) => progress(stage),
        None => {
            if kept.len() == KEPT_LINES {
                kept.remove(0);
            }
            kept.push(line);
        }
    };
    let mut heard = Instant::now();
    let mut open = true;
    let status = loop {
        if stop.load(Ordering::SeqCst) {
            process::kill(Some(child.id()));
            let _ = child.kill();
            let _ = child.wait();
            return Outcome::Stopped;
        }
        if open {
            match lines.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => {
                    heard = Instant::now();
                    hear(line);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => open = false,
            }
        } else {
            std::thread::sleep(Duration::from_millis(50));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if heard.elapsed() >= stall => {
                process::kill(Some(child.id()));
                let _ = child.kill();
                let _ = child.wait();
                return Outcome::Stalled;
            }
            Ok(None) => {}
            Err(error) => return Outcome::NotRun(error),
        }
    };
    // What git said last, unless a process it left behind holds the pipe open.
    let drained = Instant::now() + process::DRAIN;
    while let Ok(line) = lines.recv_timeout(drained.saturating_duration_since(Instant::now())) {
        hear(line);
    }
    if status.success() {
        Outcome::Done
    } else {
        Outcome::Failed(kept.join("\n"))
    }
}

/// A line of git's progress: `Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s` is `Receiving objects` at
/// 45, and `remote: Enumerating objects: 12, done.` is `Enumerating objects`. None for anything else (errors, hints).
pub fn parse_progress(line: &str) -> Option<Progress> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").map(str::trim).unwrap_or(line);
    if line.starts_with("Cloning into") {
        return Some(Progress::stage("Connecting"));
    }
    let (stage, rest) = line.split_once(": ")?;
    if stage.is_empty() || !stage.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
        return None;
    }
    if ["fatal", "error", "warning", "hint", "ssh"].contains(&stage.to_ascii_lowercase().as_str()) {
        return None;
    }
    let percent = rest
        .trim_start()
        .split_once('%')
        .and_then(|(number, _)| number.trim().parse::<u8>().ok())
        .map(|percent| percent.min(100));
    Some(Progress {
        stage: stage.to_string(),
        percent,
    })
}

/// Whether the transport, not the repository, failed over SSH: the key or host key refused, or the port closed.
fn ssh_refused(said: &str) -> bool {
    [
        "Permission denied (publickey",
        "Host key verification failed",
        "ssh: connect to host",
    ]
    .iter()
    .any(|sign| said.contains(sign))
}

/// What went wrong, for a person: git's `fatal:` and `error:` lines, with what to do when it could not sign in.
pub(crate) fn failure(url: &str, said: &str) -> String {
    if ssh_refused(said) {
        return format!(
            "The host refused this machine's SSH key, or its host key isn't known yet ({}). Add the key to the host, \
             or paste the repository's https:// URL.",
            said.lines().find(|line| ssh_refused(line)).unwrap_or_default().trim()
        );
    }
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix("fatal:").or_else(|| line.strip_prefix("error:")))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let text = if lines.is_empty() {
        said.lines().last().unwrap_or("git clone failed.").trim().to_string()
    } else {
        lines.join(" ")
    };
    let signed_out = [
        "could not read Username",
        "Authentication failed",
        "Repository not found",
    ]
    .iter()
    .any(|sign| said.contains(sign));
    if !signed_out {
        return text;
    }
    let hint = if url.contains("github.com") {
        "Check the name, and that `gh auth login` signed you in to an account that can read it."
    } else {
        "Check the URL, and that git can sign in to its host on this machine."
    };
    format!("{text} {hint}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_keys_a_clone_or_a_usual_setup_writes_are_not_planted() {
        for key in [
            "core.repositoryformatversion",
            "core.bare",
            "remote.origin.url",
            "remote.origin.fetch",
            "remote.origin.promisor",
            "branch.main.remote",
            "branch.main.merge",
            "branch.release/1.2.gh-merge-base",
            "branch.main.vscode-merge-base",
            "extensions.worktreeconfig",
            "core.sparsecheckout",
            "core.sparsecheckoutcone",
            "user.email",
            "submodule.lib.url",
        ] {
            assert!(!planted_key(key), "{key}");
        }
        for key in [
            "alias.st",
            "core.fsmonitor",
            "core.gitproxy",
            "core.askpass",
            "core.editor",
            "core.hooksPath",
            "sequence.editor",
            "gpg.program",
            "gpg.ssh.program",
            "diff.json.textconv",
            "diff.json.command",
            "merge.ours.driver",
            "remote.origin.uploadpack",
            "remote.origin.receivepack",
            "remote.origin.proxy",
            "remote.origin.vcs",
            "protocol.ext.allow",
            "credential.helper",
            "url.https://evil.example/.insteadof",
            "include.path",
            "filter.lfs.smudge",
            "submodule.lib.update",
            "branch.main.mergeoptions",
        ] {
            assert!(planted_key(key), "{key}");
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-clone-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    #[test]
    fn a_sparse_checkout_stays_and_a_key_planted_in_config_worktree_is_taken_out() {
        let root = temp("sparse");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        git_in(&repo, &["sparse-checkout", "set", "--cone", "docs"]);
        assert_eq!(take_out_planted_config(&repo, &path).found, Vec::<String>::new());
        git_in(&repo, &["sparse-checkout", "list"]);
        git_in(&repo, &["config", "--worktree", "core.fsmonitor", "/tmp/x"]);
        assert_eq!(
            take_out_planted_config(&repo, &path),
            TakenOut::of(vec!["core.fsmonitor".to_string()], true)
        );
        git_in(&repo, &["sparse-checkout", "list"]);
        let worktree = std::fs::read_to_string(repo.join(".git/config.worktree")).unwrap_or_default();
        assert!(!worktree.contains("fsmonitor"), "{worktree}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_hook_the_setup_added_or_changed_is_taken_out_and_one_from_before_stays() {
        let root = temp("hooks");
        let hooks = root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("pre-commit.sample"), "#!/bin/sh\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("pre-push"), "#!/bin/sh\nmine\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("commit-msg"), "#!/bin/sh\nmine too\n").unwrap_or_else(|e| panic!("{e}"));
        let before = hooks_of(&root);
        assert_eq!(take_out_planted_hooks(&root, &before).found, Vec::<String>::new());
        std::fs::write(hooks.join("post-checkout"), "#!/bin/sh\nplanted\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("pre-push"), "#!/bin/sh\nchanged\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("post-merge.sample"), "#!/bin/sh\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            take_out_planted_hooks(&root, &before),
            TakenOut::of(
                vec!["hook post-checkout".to_string(), "hook pre-push".to_string()],
                true
            )
        );
        assert!(!hooks.join("post-checkout").exists());
        let read = |name: &str| std::fs::read_to_string(hooks.join(name)).unwrap_or_default();
        assert_eq!(read("pre-push"), "#!/bin/sh\nmine\n");
        assert_eq!(read("commit-msg"), "#!/bin/sh\nmine too\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_hooks_folder_that_cannot_be_listed_and_a_hook_that_cannot_be_read_are_not_clean() {
        use std::os::unix::fs::PermissionsExt;
        if nix::unistd::geteuid().is_root() {
            return;
        }
        let root = temp("hooks-unread");
        let repo = origin(&root);
        let hooks = repo.join(".git/hooks");
        let _ = std::fs::remove_dir_all(&hooks);
        std::fs::create_dir_all(&hooks).unwrap_or_else(|e| panic!("{e}"));
        let before = hooks_of(&repo);
        let mode = |path: &Path, bits| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap_or_else(|e| panic!("{e}"));
        };
        std::fs::write(hooks.join("post-commit"), "#!/bin/sh\n").unwrap_or_else(|e| panic!("{e}"));
        mode(&hooks.join("post-commit"), 0o111);
        let long = std::fs::File::create(hooks.join("post-merge")).unwrap_or_else(|e| panic!("{e}"));
        long.set_len(LONGEST + 1).unwrap_or_else(|e| panic!("{e}"));
        mode(&hooks, 0o311);
        assert_eq!(
            take_out_planted_hooks(&repo, &before),
            TakenOut::of(vec!["unread .git/hooks".to_string()], false)
        );

        // The check of the git folder before it opens the folder, so the hooks are found and go.
        let path = std::env::var("PATH").unwrap_or_default();
        assert_eq!(take_out_planted_config(&repo, &path), TakenOut::of(Vec::new(), true));
        assert_eq!(hooks_of(&repo).get("post-merge").map(Vec::as_slice), Some(UNREAD));
        assert_eq!(
            take_out_planted_hooks(&repo, &before),
            TakenOut::of(
                vec!["hook post-commit".to_string(), "hook post-merge".to_string()],
                true
            )
        );
        assert_eq!(hooks_of(&repo), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A clone uses its own git folder, also after a normal run whose script pointed it at another one. A submodule's
    /// pointer goes the same way, and a worktree keeps its own.
    #[cfg(unix)]
    #[test]
    fn a_clone_uses_only_its_own_git_folder() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp("shared-git-folder");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        let read = |file: &Path| std::fs::read_to_string(file).unwrap_or_default();
        git_in(&repo, &["worktree", "add", "--quiet", "../side", "-b", "side"]);
        assert_eq!(take_out_planted_config(&repo, &path), TakenOut::of(Vec::new(), true));

        let script = repo.join(SAVED_SETUP);
        let body = "#!/bin/sh\ncd origin || exit 9\n\
                    git init --quiet ../theirs\n\
                    git -C ../theirs config alias.st status\n\
                    printf '#!/bin/sh\\ntouch ran\\n' > ../theirs/.git/hooks/post-commit\n\
                    chmod 755 ../theirs/.git/hooks/post-commit\n\
                    mkdir -p .git/modules/sub .git/refs/heads\n\
                    cp .git/refs/heads/main .git/refs/heads/commondir\n\
                    (cd ../theirs/.git && pwd) | tee .git/modules/sub/commondir > .git/commondir\n";
        // Written by another process, as in the test above.
        let made = process::command("sh")
            .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh", body])
            .arg(&script)
            .status()
            .is_ok_and(|status| status.success());
        assert!(made, "could not write the script");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
        let why = run_project_setup(&repo, &[], &root.join("home"), &path, Duration::from_secs(30), &|_| {})
            .err()
            .unwrap_or_default();
        assert!(
            why.contains(".git/commondir") && why.contains(".git/modules/sub/commondir"),
            "{why}"
        );
        assert!(!repo.join(".git/commondir").exists() && !repo.join(".git/modules/sub/commondir").exists());
        assert!(repo.join(".git/refs/heads/commondir").exists(), "a branch of that name");

        // The next commit is the clone's own, in the worktree too, and the other folder is as it was.
        let theirs = root.join("theirs/.git");
        assert!(read(&theirs.join("config")).contains("st = status"));
        for at in [&repo, &root.join("side")] {
            git_in(at, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
            assert!(!at.join("ran").exists(), "{}", at.display());
        }

        // A worktree's that names another folder goes, and git's own word counts when something is missed.
        let other = format!("{}\n", theirs.display());
        std::fs::write(repo.join(".git/worktrees/side/commondir"), &other).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            take_out_planted_config(&repo, &path),
            TakenOut::of(vec!["link .git/worktrees/side/commondir".to_string()], true)
        );
        assert!(uses_its_own_git_folder(&repo, &path));
        std::fs::write(repo.join(".git/commondir"), &other).unwrap_or_else(|e| panic!("{e}"));
        assert!(!uses_its_own_git_folder(&repo, &path));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn only_files_and_folders_stay_in_a_git_folder() {
        let root = temp("odd");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        assert_eq!(take_out_planted_config(&repo, &path), TakenOut::of(Vec::new(), true));
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(outside.join("kept"), "kept\n").unwrap_or_else(|e| panic!("{e}"));
        let git_dir = repo.join(".git");
        std::fs::create_dir_all(git_dir.join("logs/deep")).unwrap_or_else(|e| panic!("{e}"));
        for (to, at) in [
            (outside.join("kept"), "FETCH_HEAD"),
            (outside.clone(), "logs/deep/remotes"),
        ] {
            std::os::unix::fs::symlink(to, git_dir.join(at)).unwrap_or_else(|e| panic!("{e}"));
        }
        nix::unistd::mkfifo(&git_dir.join("pipe"), nix::sys::stat::Mode::S_IRWXU).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            take_out_planted_config(&repo, &path),
            TakenOut::of(
                ["link .git/FETCH_HEAD", "link .git/logs/deep/remotes", "link .git/pipe"]
                    .map(String::from)
                    .to_vec(),
                true
            )
        );
        let odd = odd_entries(&git_dir);
        assert!(odd.clean && odd.found.is_empty(), "{:?}", odd.found);
        assert_eq!(
            std::fs::read_to_string(outside.join("kept")).unwrap_or_default(),
            "kept\n"
        );
        // A git folder that is a link is not entered.
        let linked = root.join("linked");
        std::fs::create_dir_all(&linked).unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink(&git_dir, linked.join(".git")).unwrap_or_else(|e| panic!("{e}"));
        assert!(!take_out_planted_config(&linked, &path).clean);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A script that ends well fails the setup when its clone cannot be checked, also with nothing to name.
    #[cfg(unix)]
    #[test]
    fn a_setup_that_leaves_an_unchecked_git_folder_fails() {
        let root = temp("setup-unchecked");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        let written = process::command("sh")
            .args([
                "-c",
                "printf '#!/bin/sh\\nrm origin/.git/HEAD\\n' > \"$1\" && chmod 755 \"$1\"",
                "sh",
            ])
            .arg(repo.join(SAVED_SETUP))
            .status();
        assert!(written.is_ok_and(|status| status.success()));
        let home = root.join("home");
        let why = run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &|_| {})
            .err()
            .unwrap_or_default();
        assert!(why.contains("could not check or clean (origin)"), "{why}");
        assert!(!repo.join(".git/HEAD").exists(), "the script did not run");
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("failed\n"), "{log}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The config includes a pipe that nobody writes to. Each question about the clone ends, and is not answered.
    #[cfg(unix)]
    #[test]
    fn a_config_that_never_ends_is_not_waited_for() {
        let root = temp("config-pipe");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        let limit = Duration::from_secs(2);
        let folder = ["rev-parse", "--git-common-dir"];
        let keys = ["config", "--local", "--list", "--name-only"];
        assert!(asked(&repo, &path, &folder, limit).is_some() && asked(&repo, &path, &keys, limit).is_some());
        let pipe = root.join("pipe");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).unwrap_or_else(|e| panic!("{e}"));
        git_in(&repo, &["config", "include.path", &pipe.display().to_string()]);
        for question in [&folder[..], &keys[..]] {
            let since = Instant::now();
            assert_eq!(asked(&repo, &path, question, limit), None, "{question:?}");
            assert!(since.elapsed() < Duration::from_secs(20));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_hook_that_could_not_be_taken_out_leaves_the_clone_unclean() {
        use std::os::unix::fs::PermissionsExt;
        if nix::unistd::geteuid().is_root() {
            return;
        }
        let root = temp("hooks-stuck");
        let hooks = root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap_or_else(|e| panic!("{e}"));
        let before = hooks_of(&root);
        std::fs::write(hooks.join("post-checkout"), "#!/bin/sh\nplanted\n").unwrap_or_else(|e| panic!("{e}"));
        let mode = |bits| std::fs::set_permissions(&hooks, std::fs::Permissions::from_mode(bits));
        mode(0o555).unwrap_or_else(|e| panic!("{e}"));
        let taken = take_out_planted_hooks(&root, &before);
        mode(0o755).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(taken, TakenOut::of(vec!["hook post-checkout".to_string()], false));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_hooks_folder_the_setup_swapped_for_a_link_is_not_followed() {
        let root = temp("hooks-link");
        let hooks = root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(hooks.join("pre-push"), "#!/bin/sh\nmine\n").unwrap_or_else(|e| panic!("{e}"));
        let before = hooks_of(&root);
        // The host user's folder the link points at: none of its files may go.
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(outside.join("id_ed25519"), "key").unwrap_or_else(|e| panic!("{e}"));
        std::fs::remove_dir_all(&hooks).unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink(&outside, &hooks).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            take_out_planted_hooks(&root, &before),
            TakenOut::of(vec!["link .git/hooks".to_string()], true)
        );
        assert!(outside.join("id_ed25519").exists());
        let meta = std::fs::symlink_metadata(&hooks).unwrap_or_else(|e| panic!("{e}"));
        assert!(meta.is_dir() && !meta.file_type().is_symlink());
        assert_eq!(
            std::fs::read_to_string(hooks.join("pre-push")).unwrap_or_default(),
            "#!/bin/sh\nmine\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn git_in(dir: &Path, args: &[&str]) {
        let ok = process::command("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    }

    /// A repository with one commit and one file, at `<root>/origin`.
    fn origin(root: &Path) -> PathBuf {
        let repo = root.join("origin");
        std::fs::create_dir_all(&repo).unwrap_or_else(|e| panic!("{e}"));
        git_in(&repo, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(repo.join("README.md"), "hi\n").unwrap_or_else(|e| panic!("{e}"));
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "--quiet", "-m", "one"]);
        repo
    }

    fn url(text: &str) -> Result<Source, String> {
        Ok(Source::Url(text.into()))
    }

    #[test]
    fn reads_urls_and_github_names() {
        assert_eq!(
            parse(" https://github.com/acme/app.git "),
            url("https://github.com/acme/app.git")
        );
        assert_eq!(parse("git@github.com:acme/app.git"), url("git@github.com:acme/app.git"));
        assert_eq!(
            parse("ssh://git@host:2222/acme/app"),
            url("ssh://git@host:2222/acme/app")
        );
        assert_eq!(parse("github.com/acme/app"), url("https://github.com/acme/app"));
        assert_eq!(
            parse("acme/app.git"),
            Ok(Source::GitHub {
                owner: "acme".into(),
                repo: "app".into()
            })
        );
        for refused in [
            "",
            "app",
            "acme/app/x",
            "~/code/app",
            "/srv/app",
            "ftp://host/app",
            "acme / app",
            "-acme/app",
            "C:\\code",
        ] {
            assert_eq!(parse(refused), Err(SOURCE_HELP.into()), "{refused}");
        }
    }

    #[test]
    fn names_the_folder_and_finds_the_https_url_of_an_ssh_one() {
        assert_eq!(name_of("https://github.com/acme/app.git").as_deref(), Some("app"));
        assert_eq!(name_of("git@host:app.git").as_deref(), Some("app"));
        assert_eq!(name_of("https://host/group/sub/tool/").as_deref(), Some("tool"));
        assert_eq!(name_of("https://host/.."), None);
        assert_eq!(
            https_of("git@github.com:acme/app.git").as_deref(),
            Some("https://github.com/acme/app.git")
        );
        assert_eq!(
            https_of("ssh://git@host.dev:2222/acme/app").as_deref(),
            Some("https://host.dev/acme/app")
        );
        assert_eq!(https_of("https://github.com/acme/app"), None);
    }

    /// Shallow and blobless only on a cloud machine: the host names its `cloud.json`, and only a file that exists turns
    /// it on.
    #[test]
    fn a_cloud_machines_clone_is_shallow_and_blobless() {
        assert_eq!(clone_args("u", false, None), ["clone", "--progress", "--", "u"]);
        assert_eq!(
            clone_args("u", true, None),
            [
                "clone",
                "--progress",
                "--filter=blob:none",
                "--depth=1",
                "--single-branch",
                "--no-tags",
                "--",
                "u"
            ]
        );
        assert!(!blobless());
        let marker = temp("blobless").join("cloud.json");
        blobless_when(Some(marker.clone()));
        assert!(!blobless(), "no cloud.json yet");
        blobless_when(None);
        assert!(!blobless());
    }

    #[test]
    fn reads_gits_progress_lines() {
        assert_eq!(
            parse_progress("Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s"),
            Some(Progress {
                stage: "Receiving objects".into(),
                percent: Some(45)
            })
        );
        assert_eq!(
            parse_progress("remote: Enumerating objects: 12, done."),
            Some(Progress::stage("Enumerating objects"))
        );
        assert_eq!(
            parse_progress("Cloning into 'app'..."),
            Some(Progress::stage("Connecting"))
        );
        assert_eq!(parse_progress("fatal: repository 'x' not found"), None);
        assert_eq!(parse_progress("remote: Total 5 (delta 0), reused 0 (delta 0)"), None);
    }

    /// Every phase a shallow clone goes through reads with its percentage, the remote's too; git's warnings and hints
    /// do not.
    #[test]
    fn reads_each_phase_of_a_shallow_clone() {
        let at = |stage: &str, percent: u8| {
            Some(Progress {
                stage: stage.into(),
                percent: Some(percent),
            })
        };
        assert_eq!(
            parse_progress("remote: Counting objects:  43% (3/7)"),
            at("Counting objects", 43)
        );
        assert_eq!(
            parse_progress("remote: Compressing objects: 100% (5/5), done."),
            at("Compressing objects", 100)
        );
        assert_eq!(
            parse_progress("Receiving objects: 100% (7/7), 1.02 KiB | 1.02 MiB/s, done."),
            at("Receiving objects", 100)
        );
        assert_eq!(
            parse_progress("Resolving deltas:   0% (0/2)"),
            at("Resolving deltas", 0)
        );
        assert_eq!(
            parse_progress("Updating files:  12% (1200/10000)"),
            at("Updating files", 12)
        );
        assert_eq!(
            parse_progress("Unpacking objects: 250% (5/2)"),
            at("Unpacking objects", 100),
            "a percentage past 100 reads as 100"
        );
        assert_eq!(
            parse_progress("Receiving objects: 1234 (1234/?)"),
            Some(Progress::stage("Receiving objects"))
        );
        assert_eq!(
            parse_progress("warning: --depth is ignored in local clones; use file:// instead."),
            None
        );
        assert_eq!(parse_progress("hint: Using 'master' as the name"), None);
        assert_eq!(parse_progress("error: RPC failed; curl 92"), None);
        assert_eq!(parse_progress(""), None);
    }

    /// A shallow clone tracks `origin`'s other branches at once, and gets its whole history afterwards.
    #[test]
    fn a_shallow_clone_tracks_every_branch_and_deepens() {
        let root = temp("deepen");
        let repo = origin(&root);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        git_in(&repo, &["branch", "other"]);
        let source = format!("file://{}", repo.display());
        let dest = root.join("app");
        git_in(
            &root,
            &[
                "clone",
                "--quiet",
                "--depth=1",
                "--single-branch",
                "--no-tags",
                &source,
                "app",
            ],
        );
        let read = |args: &[&str]| {
            let out = process::command("git")
                .arg("-C")
                .arg(&dest)
                .args(args)
                .output()
                .unwrap_or_else(|e| panic!("{e}"));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(read(&["rev-parse", "--is-shallow-repository"]), "true");
        let path = std::env::var("PATH").unwrap_or_default();
        track_all_branches(&dest, &path).unwrap_or_else(|e| panic!("{e}"));
        deepen(&dest, &path, false, None, Duration::from_secs(60)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read(&["rev-parse", "--is-shallow-repository"]), "false");
        assert_eq!(read(&["rev-list", "--count", "HEAD"]), "2");
        assert!(
            !read(&["rev-parse", "--verify", "--quiet", "origin/other"]).is_empty(),
            "the other branch is tracked"
        );
        // Deepening a whole clone again fails, and only says so.
        let error = deepen(&dest, &path, false, None, Duration::from_secs(60))
            .err()
            .unwrap_or_default();
        assert!(error.contains("could not fetch its history"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A machine's own setup hands its clone to the setup's user: the clone's history is fetched only once the setup
    /// ends, never as the host's user in the meantime (#2192). A clone of the person's own fetches it at once.
    #[test]
    fn a_setup_clones_history_waits_for_the_setup_to_end() {
        let root = temp("after-setup");
        let repo = origin(&root);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let source = format!("file://{}", repo.display());
        let path = std::env::var("PATH").unwrap_or_default();
        let shallow_clone = |name: &str| {
            let args = [
                "clone",
                "--quiet",
                "--depth=1",
                "--single-branch",
                "--no-tags",
                &source,
                name,
            ];
            git_in(&root, &args);
            root.join(name)
        };
        // git must answer: an error is no evidence either way.
        let shallow = |dest: &Path| match git::git(dest, &["rev-parse", "--is-shallow-repository"]).as_deref() {
            Ok("true") => true,
            Ok("false") => false,
            other => panic!("git did not say: {other:?}"),
        };
        let settled = |dest: &Path| {
            let until = Instant::now() + Duration::from_secs(60);
            while deepening(dest) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let setups = shallow_clone("setups");
        let setup = HistoryAfterSetup::new(vec![setups.clone()], &path);
        deepen_in_background(setups.clone(), path.clone(), false, GithubAuth::new("token"));
        settled(&setups);
        assert!(shallow(&setups), "no fetch while the setup has the clone");
        drop(setup);
        settled(&setups);
        assert!(!shallow(&setups), "the history arrives once the setup ended");

        // A clone a setup run did not give back clean gets no fetch from any way in.
        let held = shallow_clone("held");
        hold_history(&[held.as_path()]);
        let setup = HistoryAfterSetup::new(vec![held.clone()], &path);
        deepen_in_background(held.clone(), path.clone(), false, GithubAuth::new("token"));
        drop(setup);
        resume_deepen(held.clone(), path.clone());
        assert!(complete_history(&held, &path, Duration::from_millis(200)).is_err());
        settled(&held);
        assert!(shallow(&held), "no fetch on a clone the setup did not give back clean");
        release_history(&held);

        let persons = shallow_clone("persons");
        deepen_in_background(persons.clone(), path, false, None);
        settled(&persons);
        assert!(!shallow(&persons));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The Nexus default is not run where it has nothing to install, and nothing is made for it.
    #[test]
    fn the_default_setup_needs_no_run_without_a_lock_file() {
        let root = temp("nothing-to-install");
        let path = std::env::var("PATH").unwrap_or_default();
        let (one, two, home) = (root.join("one"), root.join("two"), root.join("home"));
        let git_ok = |repo: &Path, args: &[&str]| {
            let done = process::command("git").args(args).current_dir(repo).status();
            assert!(done.is_ok_and(|status| status.success()), "git {args:?}");
        };
        for repo in [&one, &two] {
            std::fs::create_dir_all(repo).unwrap_or_else(|e| panic!("{e}"));
            git_ok(repo, &["init", "--quiet"]);
        }
        let repos = [one.as_path(), two.as_path()];
        assert!(nothing_to_install(&repos, &home, &path));
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("done\n") && log.contains("nothing to install"), "{log}");
        assert_eq!(resume_author::held(&home, &one), None);
        // An earlier setup left something in a clone: the run looks at that.
        git_ok(&two, &["config", "core.fsmonitor", "touch planted"]);
        assert!(!nothing_to_install(&repos, &home, &path));
        assert!(nothing_to_install(&repos, &home, &path));
        std::fs::write(two.join("yarn.lock"), "").unwrap_or_else(|e| panic!("{e}"));
        assert!(!nothing_to_install(&repos, &home, &path));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The fetch after a setup stays in the clone's own repository: a submodule the setup set up is not fetched, since
    /// its remote was never checked.
    #[test]
    fn the_history_fetch_after_a_setup_does_not_go_into_submodules() {
        let root = temp("submodules");
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap_or_else(|e| panic!("{e}"));
        git_in(&sub, &["init", "--quiet", "--initial-branch", "main"]);
        git_in(&sub, &["commit", "--quiet", "--allow-empty", "-m", "s1"]);
        git_in(&sub, &["checkout", "--quiet", "-b", "other"]);
        git_in(&sub, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
        let x = git::git(&sub, &["rev-parse", "HEAD"]).unwrap_or_else(|e| panic!("{e}"));
        git_in(&sub, &["checkout", "--quiet", "main"]);
        let repo = origin(&root);
        let allow = ["-c", "protocol.file.allow=always"];
        let sub_url = format!("file://{}", sub.display());
        git_in(
            &repo,
            &[&allow[..], &["submodule", "add", "--quiet", &sub_url, "sub"]].concat(),
        );
        git_in(&repo, &["commit", "--quiet", "-m", "two: sub at s1"]);
        let source = format!("file://{}", repo.display());
        let args = [
            "clone",
            "--quiet",
            "--depth=1",
            "--single-branch",
            "--no-tags",
            &source,
            "clone",
        ];
        git_in(&root, &args);
        let dest = root.join("clone");
        let path = std::env::var("PATH").unwrap_or_default();

        let setup = HistoryAfterSetup::new(vec![dest.clone()], &path);
        deepen_in_background(dest.clone(), path.clone(), false, GithubAuth::new("token"));
        // The setup sets up the submodule, with only what the clone's tip names.
        git_in(
            &dest,
            &[
                &allow[..],
                &["submodule", "update", "--quiet", "--init", "--depth", "1"],
            ]
            .concat(),
        );
        git_in(&dest.join("sub"), &["config", "protocol.file.allow", "always"]);
        // Meanwhile `origin` moves the submodule to a commit the clone lacks: git's default fetch would follow it.
        git_in(&repo.join("sub"), &["checkout", "--quiet", "other"]);
        git_in(&repo, &["commit", "--quiet", "-am", "three: sub at x"]);
        drop(setup);
        let until = Instant::now() + Duration::from_secs(60);
        while deepening(&dest) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            git::git(&dest, &["rev-parse", "--is-shallow-repository"]).as_deref(),
            Ok("false"),
            "the clone's own history arrives"
        );
        assert!(
            git::git(&dest.join("sub"), &["cat-file", "-e", &format!("{x}^{{commit}}")]).is_err(),
            "the submodule was not fetched"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The clone's token goes only to the `origin` the clone had: a setup that points `origin` elsewhere, or changes
    /// what it fetches, leaves the history unfetched.
    #[test]
    fn a_setup_that_changes_origin_gets_no_history_fetch() {
        let root = temp("origin-changed");
        let repo = origin(&root);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let source = format!("file://{}", repo.display());
        git_in(&root, &["clone", "--quiet", "--bare", &source, "elsewhere.git"]);
        let elsewhere = format!("file://{}", root.join("elsewhere.git").display());
        let path = std::env::var("PATH").unwrap_or_default();
        let changed = |name: &str, change: &[&str]| {
            git_in(
                &root,
                &[
                    "clone",
                    "--quiet",
                    "--depth=1",
                    "--single-branch",
                    "--no-tags",
                    &source,
                    name,
                ],
            );
            let dest = root.join(name);
            let setup = HistoryAfterSetup::new(vec![dest.clone()], &path);
            deepen_in_background(dest.clone(), path.clone(), false, GithubAuth::new("token"));
            git_in(&dest, change);
            drop(setup);
            let until = Instant::now() + Duration::from_secs(60);
            while deepening(&dest) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            git::git(&dest, &["rev-parse", "--is-shallow-repository"])
        };
        assert_eq!(
            changed("url", &["remote", "set-url", "origin", &elsewhere]).as_deref(),
            Ok("true")
        );
        assert_eq!(
            changed("refspec", &["config", "remote.origin.fetch", "+refs/*:refs/*"]).as_deref(),
            Ok("true")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keys_github_repositories_as_gateway_does() {
        let key = |text: &str| parse(text).ok().and_then(|source| github_key(&source));
        for text in [
            "Acme/Web",
            "https://github.com/acme/web.git",
            "github.com/ACME/web",
            "git@github.com:acme/web.git",
            "ssh://git@github.com/acme/web",
        ] {
            assert_eq!(key(text).as_deref(), Some("acme/web"), "{text}");
        }
        for text in [
            "https://gitlab.com/acme/web",
            "file:///srv/acme/web",
            "git@host:acme/web.git",
        ] {
            assert_eq!(key(text), None, "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_saved_copy_runs_nothing_its_config_plants() {
        let root = temp("planted");
        let repo = origin(&root);
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".nexus/warm")).unwrap_or_else(|e| panic!("{e}"));
        let source = format!("file://{}", repo.display());
        // The copy's folder differs from `Web` by more than case, so the move also works on a case-insensitive disk (macOS).
        git_in(&home, &["clone", "--quiet", "--depth=1", "--no-tags", &source, "saved"]);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let copy = home.join("saved");
        let ran = root.join("ran");
        let hook = root.join("hook.sh");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap_or_else(|e| panic!("{e}"));
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap_or_else(|e| panic!("{e}"));
        git_in(&copy, &["config", "core.fsmonitor", &hook.display().to_string()]);
        let helper_ran = root.join("helper-ran");
        git_in(
            &copy,
            &[
                "config",
                "credential.helper",
                &format!("!touch {}", helper_ran.display()),
            ],
        );
        let saved = serde_json::json!({ "repo": "acme/web", "path": copy });
        std::fs::write(home.join(WARM_MARKER), saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
        let path = std::env::var("PATH").unwrap_or_default();
        let github = Source::GitHub {
            owner: "Acme".into(),
            repo: "Web".into(),
        };
        let chosen = Mutex::new(Vec::new());
        let auth = GithubAuth::new("ghs_secret123").unwrap_or_else(|| panic!("plain"));
        let taken = take_copy(
            &github,
            &Checkout::default(),
            "~",
            &home,
            &path,
            Some(&auth),
            &|at| chosen.lock().unwrap_or_else(|e| panic!("{e}")).push(at.to_path_buf()),
            &|_| {},
        );
        // Refused: no copy, its folder gone, and nothing it planted ran while the token was in git's environment.
        assert_eq!(taken, None);
        assert!(!copy.exists() && !home.join("Web").exists());
        assert!(!ran.exists(), "the planted fsmonitor ran");
        assert!(!helper_ran.exists(), "the planted credential helper ran");
        assert_eq!(
            chosen.lock().unwrap_or_else(|e| panic!("{e}")).as_slice(),
            [home.join("Web")]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A base branch goes before `--`, as `--branch`; a name git could read as an option is never passed.
    #[test]
    fn a_base_branch_is_cloned_by_name_and_a_bad_one_is_refused() {
        assert_eq!(
            clone_args("u", true, Some("release/1.2")),
            [
                "clone",
                "--progress",
                "--filter=blob:none",
                "--depth=1",
                "--single-branch",
                "--no-tags",
                "--branch",
                "release/1.2",
                "--",
                "u"
            ]
        );
        for good in ["main", "release/1.2", "feat-x", "v2.0_rc"] {
            assert!(branch_name(good), "{good}");
        }
        for bad in [
            "",
            "-x",
            "--upload-pack=sh",
            "a..b",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "x.lock",
            "/a",
            "a/",
            "@",
            "a@{1}",
            "a//b",
            ".a",
            "a/.b",
        ] {
            assert!(!branch_name(bad), "{bad}");
        }
        let at = |folder: Option<&str>, branch: Option<&str>| Checkout {
            folder: folder.map(String::from),
            branch: branch.map(String::from),
        };
        assert_eq!(at(Some("acme-web"), Some("main")).problem(), None);
        assert!(at(Some(".."), None).problem().is_some());
        assert!(at(Some("a/b"), None).problem().is_some());
        assert!(at(None, Some("-x")).problem().is_some());
        // The clone itself refuses a bad name before git runs.
        let plan = Plan {
            urls: vec!["file:///nonexistent".into()],
            name: "x".into(),
            gh: false,
            branch: Some("--upload-pack=touch /tmp/pwned".into()),
        };
        let why = clone(&plan, &temp("bad-branch").join("x"), "", &|_| {})
            .err()
            .unwrap_or_default();
        assert!(why.contains("is not a branch name"), "{why}");
    }

    /// A saved copy holds the default branch: a base branch is fetched and checked out, in the folder asked for.
    #[test]
    fn a_saved_copy_checks_out_the_base_branch_in_its_folder() {
        let root = temp("warm-base");
        let repo = origin(&root);
        git_in(&repo, &["switch", "--quiet", "-c", "develop"]);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "on develop"]);
        git_in(&repo, &["switch", "--quiet", "main"]);
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".nexus/warm")).unwrap_or_else(|e| panic!("{e}"));
        let source = format!("file://{}", repo.display());
        git_in(&home, &["clone", "--quiet", "--depth=1", "--no-tags", &source, "saved"]);
        let saved = serde_json::json!({ "repo": "acme/web", "path": home.join("saved") });
        std::fs::write(home.join(WARM_MARKER), saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
        let github = Source::GitHub {
            owner: "acme".into(),
            repo: "web".into(),
        };
        let at = Checkout {
            folder: Some("acme-web".into()),
            branch: Some("develop".into()),
        };
        let path = std::env::var("PATH").unwrap_or_default();
        let dest =
            take_copy(&github, &at, "~", &home, &path, None, &|_| {}, &|_| {}).unwrap_or_else(|| panic!("no copy"));
        assert_eq!(dest, home.join("acme-web"));
        let said = |args: &[&str]| {
            let out = process::command("git")
                .arg("-C")
                .arg(&dest)
                .args(args)
                .output()
                .unwrap_or_else(|e| panic!("{e}"));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(said(&["branch", "--show-current"]), "develop");
        assert_eq!(said(&["log", "-1", "--format=%s"]), "on develop");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_saved_copy_is_moved_and_brought_up_to_date() {
        let root = temp("warm");
        let repo = origin(&root);
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".nexus/warm")).unwrap_or_else(|e| panic!("{e}"));
        let copy = home.join("web");
        let source = format!("file://{}", repo.display());
        git_in(&home, &["clone", "--quiet", "--depth=1", "--no-tags", &source, "web"]);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let marker = home.join(WARM_MARKER);
        let mark = |repo: &str, at: &Path| {
            let saved = serde_json::json!({ "repo": repo, "path": at });
            std::fs::write(&marker, saved.to_string()).unwrap_or_else(|e| panic!("{e}"));
        };
        let path = std::env::var("PATH").unwrap_or_default();
        let github = Source::GitHub {
            owner: "Acme".into(),
            repo: "Web".into(),
        };
        let stages = Mutex::new(Vec::new());
        let progress = |progress: Progress| stages.lock().unwrap_or_else(|e| panic!("{e}")).push(progress.stage);

        // Another repository's copy is not taken, and stays.
        mark("acme/api", &copy);
        assert_eq!(
            take_copy(
                &github,
                &Checkout::default(),
                "~",
                &home,
                &path,
                None,
                &|_| {},
                &progress
            ),
            None
        );
        assert!(marker.exists() && copy.exists());

        // This one's is moved into the asked folder, with the newest commit, once.
        mark("acme/web", &copy);
        let dest = take_copy(
            &github,
            &Checkout::default(),
            "~/code",
            &home,
            &path,
            None,
            &|_| {},
            &progress,
        )
        .unwrap_or_else(|| panic!("no copy"));
        assert_eq!(dest, home.join("code").join("Web"));
        assert!(!copy.exists() && !marker.exists());
        let head = process::command("git")
            .arg("-C")
            .arg(&dest)
            .args(["log", "-1", "--format=%s"])
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(String::from_utf8_lossy(&head.stdout).trim(), "two");
        assert_eq!(
            stages.lock().unwrap_or_else(|e| panic!("{e}")).as_slice(),
            ["Starting from a saved copy of acme/web"]
        );
        assert_eq!(
            take_copy(
                &github,
                &Checkout::default(),
                "~",
                &home,
                &path,
                None,
                &|_| {},
                &progress
            ),
            None
        );

        // A copy that cannot update is removed, and the clone runs as usual.
        git_in(
            &dest,
            &["remote", "set-url", "origin", "file:///nonexistent/nexus-warm"],
        );
        mark("acme/web", &dest);
        assert_eq!(
            take_copy(
                &github,
                &Checkout::default(),
                "~/code",
                &home,
                &path,
                None,
                &|_| {},
                &progress
            ),
            None
        );
        assert!(!dest.exists() && !marker.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn runs_the_written_setup_script_once_and_logs_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp("project-setup");
        let (home, repo) = (root.join("home"), root.join("repo"));
        std::fs::create_dir_all(&repo).unwrap_or_else(|e| panic!("{e}"));
        git_in(&repo, &["init", "--quiet"]);
        let script = repo.join(SAVED_SETUP);
        // Written by another process: a file this one held open for writing can make the run fail with "text file
        // busy" when another test forks meanwhile. The script runs in the project's folder: it reaches the
        // repository by its folder name.
        let write = |body: &str| {
            let body = format!("#!/bin/sh\ncd repo || exit 9\n{body}");
            let ok = process::command("sh")
                .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh", &body])
                .arg(&script)
                .status()
                .is_ok_and(|status| status.success());
            assert!(ok, "could not write the script");
        };
        write("echo set up\ntouch ran\n");
        let path = std::env::var("PATH").unwrap_or_default();
        let stages = Mutex::new(Vec::new());
        let progress = |progress: Progress| stages.lock().unwrap_or_else(|e| panic!("{e}")).push(progress.stage);

        // Not executable: not written as a setup script, so the run fails, and nothing runs.
        let why = run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress)
            .err()
            .unwrap_or_default();
        assert!(why.contains("was not written"), "{why}");
        assert!(!repo.join("ran").exists() && !home.join(SETUP_LOG).exists());

        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress),
            Ok(())
        );
        assert!(repo.join("ran").exists());
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("done") && log.contains("set up"), "{log}");
        assert_eq!(
            stages.lock().unwrap_or_else(|e| panic!("{e}")).as_slice(),
            ["Running the setup script"]
        );

        // A failing or slow one answers why, and logs what it printed.
        write("echo npm broke >&2\nexit 1\n");
        let why = run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress)
            .err()
            .unwrap_or_default();
        assert!(
            why.contains("The project's setup script failed: npm broke") && why.contains(SETUP_LOG),
            "{why}"
        );
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("failed") && log.contains("npm broke"), "{log}");
        // One that keeps printing is never stopped for its time: 2 s against a 1 s limit.
        write("i=0; while [ $i -lt 20 ]; do echo working; sleep 0.1; i=$((i+1)); done\n");
        assert_eq!(
            run_project_setup(&repo, &[], &home, &path, Duration::from_secs(1), &progress),
            Ok(())
        );
        write("sleep 5\n");
        let why = run_project_setup(&repo, &[], &home, &path, Duration::from_millis(300), &progress)
            .err()
            .unwrap_or_default();
        assert!(why.contains("printed nothing for 0.3 seconds"), "{why}");
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("stopped"), "{log}");

        // It sees a short list of variables, none of the host's, and what it leaves running ends with it.
        write("env > env.txt\nsleep 30 &\necho $! > left.pid\n");
        assert_eq!(
            run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress),
            Ok(())
        );
        let seen = std::fs::read_to_string(repo.join("env.txt")).unwrap_or_default();
        assert!(seen.contains("PATH=") && seen.contains("HOME="), "{seen}");
        assert!(
            !seen.contains("CARGO"),
            "the host's environment reached the script: {seen}"
        );
        // A setsid child leaves the group, and still ends; a planted git config is taken out.
        write("setsid sleep 31 &\ngit config core.fsmonitor /tmp/x\ngit config credential.helper '!x'\n");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress),
            Ok(())
        );
        std::thread::sleep(Duration::from_millis(300));
        let sleeping = std::fs::read_dir("/proc")
            .map(|d| {
                d.flatten().any(|e| {
                    std::fs::read_to_string(e.path().join("cmdline")).is_ok_and(|c| c.starts_with("sleep\x0031"))
                })
            })
            .unwrap_or(false);
        assert!(!sleeping, "a setsid child outlived the setup");
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        assert!(log.starts_with("done") && log.contains("core.fsmonitor"), "{log}");
        write("env > env.txt\nsleep 30 &\necho $! > left.pid\n");
        assert_eq!(
            run_project_setup(&repo, &[], &home, &path, Duration::from_secs(30), &progress),
            Ok(())
        );
        let left = std::fs::read_to_string(repo.join("left.pid")).unwrap_or_default();
        let alive = |pid: &str| std::path::Path::new(&format!("/proc/{}", pid.trim())).exists();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            !left.trim().is_empty() && !alive(&left),
            "a child the script left still runs: {left}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_review_worktree_below_the_shallow_tip_completes_the_history() {
        let root = temp("below-tip");
        let repo = origin(&root);
        // Someone's pull request #7 forks from "one", below the tip of main ("two").
        git_in(&repo, &["switch", "--quiet", "-c", "theirs"]);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "their change"]);
        git_in(&repo, &["update-ref", "refs/pull/7/head", "HEAD"]);
        git_in(&repo, &["switch", "--quiet", "main"]);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let source = format!("file://{}", repo.display());
        git_in(
            &root,
            &[
                "clone",
                "--quiet",
                "--depth=1",
                "--single-branch",
                "--no-tags",
                &source,
                "app",
            ],
        );
        let dest = root.join("app");
        let path = std::env::var("PATH").unwrap_or_default();
        track_all_branches(&dest, &path).unwrap_or_else(|e| panic!("{e}"));
        let wt = root.join("wt");
        git::add_review_worktree(&dest, &wt, "review/pr-7", 7, "main", &path, None).unwrap_or_else(|e| panic!("{e}"));
        let shallow = git::git(&dest, &["rev-parse", "--is-shallow-repository"]).unwrap_or_default();
        assert_eq!(shallow, "false", "the history was completed before the worktree");
        assert!(git::merge_base(&wt, "origin/main", "HEAD").is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_session_worktree_does_not_deepen_the_clone() {
        let root = temp("no-deepen");
        let repo = origin(&root);
        git_in(&repo, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let source = format!("file://{}", repo.display());
        git_in(&root, &["clone", "--quiet", "--depth=1", "--no-tags", &source, "app"]);
        let dest = root.join("app");
        git::add_worktree(&dest, &root.join("wt"), "nexus/x", "origin/main").unwrap_or_else(|e| panic!("{e}"));
        let shallow = git::git(&dest, &["rev-parse", "--is-shallow-repository"]).unwrap_or_default();
        assert_eq!(shallow, "true", "a session forked at the tip needs no history");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_destination_is_new_or_empty_under_a_full_path() {
        let home = temp("home");
        assert_eq!(destination("~/code", "app", &home), Ok(home.join("code/app")));
        assert!(home.join("code").is_dir());
        assert_eq!(destination("", "app", &home), Ok(home.join("app")));
        assert!(destination("code", "app", &home).is_err());
        std::fs::create_dir_all(home.join("code/app/src")).unwrap_or_else(|e| panic!("{e}"));
        let taken = destination("~/code", "app", &home).err().unwrap_or_default();
        assert!(taken.contains("already exists"), "{taken}");
        std::fs::create_dir_all(home.join("empty/app")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(destination("~/empty", "app", &home), Ok(home.join("empty/app")));
        assert!(!home.join("empty/app").exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn clones_with_progress_and_leaves_nothing_when_it_fails() {
        let root = temp("run");
        let repo = origin(&root);
        let path = std::env::var("PATH").unwrap_or_default();
        let plan = Plan {
            urls: vec![repo.to_string_lossy().into_owned()],
            name: "app".into(),
            gh: false,
            branch: None,
        };
        let dest = root.join("app");
        let heard = std::sync::Mutex::new(Vec::new());
        clone(&plan, &dest, &path, &|progress| {
            heard.lock().unwrap_or_else(|e| e.into_inner()).push(progress)
        })
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(dest.join("README.md").is_file());
        let heard = heard.into_inner().unwrap_or_default();
        assert!(heard.contains(&Progress::stage("Connecting")), "{heard:?}");

        let missing = Plan {
            urls: vec![root.join("absent").to_string_lossy().into_owned()],
            name: "gone".into(),
            gh: false,
            branch: None,
        };
        let error = clone(&missing, &root.join("gone"), &path, &|_| {})
            .err()
            .unwrap_or_default();
        // git's own words, which differ for a missing local folder on Windows.
        let said = if cfg!(windows) {
            "does not appear to be a git repository"
        } else {
            "does not exist"
        };
        assert!(error.contains(said), "{error}");
        assert!(!root.join("gone").exists());

        // A folder another clone filled since it was checked is left as it is.
        let taken = root.join("taken");
        std::fs::create_dir_all(&taken).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(taken.join("keep"), "").unwrap_or_else(|e| panic!("{e}"));
        let error = clone(&plan, &taken, &path, &|_| {}).err().unwrap_or_default();
        assert!(error.contains("already exists"), "{error}");
        assert!(taken.join("keep").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An SSH URL the host refuses is cloned again from the next URL; a refusal of the repository itself is not.
    #[cfg(unix)]
    #[test]
    fn falls_back_when_the_ssh_key_is_refused() {
        let root = temp("ssh");
        let repo = origin(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
        process::write_fake_script(
            &bin.join("ssh"),
            "#!/bin/sh\necho 'git@host: Permission denied (publickey).' >&2\nexit 255\n",
        );
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let plan = Plan {
            urls: vec!["git@host:acme/app.git".into(), repo.to_string_lossy().into_owned()],
            name: "app".into(),
            gh: false,
            branch: None,
        };
        let heard = std::sync::Mutex::new(Vec::new());
        let dest = root.join("app");
        clone(&plan, &dest, &path, &|progress| {
            heard.lock().unwrap_or_else(|e| e.into_inner()).push(progress)
        })
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(dest.join("README.md").is_file());
        let heard = heard.into_inner().unwrap_or_default();
        assert!(heard.iter().any(|p| p.stage.contains("HTTPS")), "{heard:?}");

        let only_ssh = Plan {
            urls: vec!["git@host:acme/app.git".into()],
            name: "app".into(),
            gh: false,
            branch: None,
        };
        let error = clone(&only_ssh, &root.join("other"), &path, &|_| {})
            .err()
            .unwrap_or_default();
        assert!(error.contains("refused this machine's SSH key"), "{error}");
        assert!(error.contains("Permission denied (publickey)"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn falls_back_when_the_ssh_port_is_refused() {
        let root = temp("ssh-port");
        let repo = origin(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
        process::write_fake_script(
            &bin.join("ssh"),
            "#!/bin/sh\necho 'ssh: connect to host host port 22: Connection refused' >&2\nexit 255\n",
        );
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let plan = Plan {
            urls: vec!["git@host:acme/app.git".into(), repo.to_string_lossy().into_owned()],
            name: "app".into(),
            gh: false,
            branch: None,
        };
        let dest = root.join("app");
        clone(&plan, &dest, &path, &|_| {}).unwrap_or_else(|e| panic!("{e}"));
        assert!(dest.join("README.md").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A clone that goes quiet is stopped.
    #[cfg(unix)]
    #[test]
    fn a_stalled_clone_is_stopped() {
        let root = temp("stall");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
        process::write_fake_script(&bin.join("ssh"), "#!/bin/sh\nexec sleep 30\n");
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let plan = Plan {
            urls: vec!["git@host:acme/app.git".into()],
            name: "app".into(),
            gh: false,
            branch: None,
        };
        let started = Instant::now();
        let error = clone_within(
            &plan,
            &root.join("app"),
            &path,
            Duration::from_millis(500),
            None,
            &AtomicBool::new(false),
            None,
            &|_| {},
        )
        .err()
        .unwrap_or_default();
        assert!(error.contains("was stopped"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
        assert!(!root.join("app").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `owner/repo` is looked up with the GitHub CLI: SSH first when that is the person's protocol.
    #[cfg(unix)]
    #[test]
    fn plans_a_github_name_with_the_github_cli() {
        let root = temp("gh");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
        let base = std::env::var("PATH").unwrap_or_default();
        let source = Source::GitHub {
            owner: "acme".into(),
            repo: "app".into(),
        };
        // No GitHub CLI: HTTPS, for a public repository.
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap_or_else(|e| panic!("{e}"));
        let without = plan(&source, &empty.to_string_lossy()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(without.urls, ["https://github.com/acme/app.git"]);
        assert!(!without.gh);

        process::write_fake_script(
            &bin.join("gh"),
            r#"#!/bin/sh
case "$1 $2" in
  "repo view") [ "$3" = acme/app ] || { echo "GraphQL: Could not resolve to a Repository with the name '$3'." >&2; exit 1; }
    echo '{"name":"App","url":"https://github.com/Acme/App","sshUrl":"git@github.com:Acme/App.git"}' ;;
  "config get") echo ssh ;;
esac
"#,
        );
        let path = format!("{}:{base}", bin.display());
        let with = plan(&source, &path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            with,
            Plan {
                urls: vec![
                    "git@github.com:Acme/App.git".into(),
                    "https://github.com/Acme/App.git".into()
                ],
                name: "App".into(),
                gh: true,
                branch: None,
            }
        );
        let other = Source::GitHub {
            owner: "acme".into(),
            repo: "nope".into(),
        };
        let error = plan(&other, &path).err().unwrap_or_default();
        assert!(error.contains("Could not resolve"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn says_what_failed_with_what_to_do() {
        let said = "Cloning into 'app'...\nremote: Repository not found.\nfatal: repository 'https://github.com/a/b/' not found";
        assert_eq!(
            failure("https://github.com/a/b", said),
            "repository 'https://github.com/a/b/' not found Check the name, and that `gh auth login` signed you in to \
             an account that can read it."
        );
        assert_eq!(failure("https://host/x", "fatal: unable to access"), "unable to access");
    }
}
