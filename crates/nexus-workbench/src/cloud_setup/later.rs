//! A project's other repositories, fetched when the task needs them. A machine that can fetch later
//! ([`Setup::set_fetch_later`]) clones only the project's first repository at boot. The agent is told the others
//! (`project_place.rs`) and fetches one with `get_repository` ([`Later::get`]), at any time.
//!
//! The clone signs in through git's own credential helper, which the host points at the session's push grant. That
//! grant names the project's repositories and gives the person's own GitHub token, so a fetch reaches no more than the
//! person and the project already do.
//!
//! A repository that arrives gets the Nexus default install, apart from the agent that works, as a setup that runs
//! behind a session does ([`super::behind`]). A machine that cannot keep it apart leaves the install to the agent.
//!
//! A host that stops in the middle of such an install owes it: the next host runs it again, with the repository as it
//! arrived. A script that began twice does not begin a third time. The machine's sessions hear it when such an install
//! does not end well ([`Later::install_again`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Inner, Phase, RepoView, Setup, install_script, plan_at, save};
use crate::clone::{self, Began};
use crate::event::{SetupStatus, WbEvent};
use crate::project_env::Secrets;

/// Under the home folder: where a clone is made before it is moved into the project's folder, so that nobody reads half
/// a repository.
const STAGING: &str = ".nexus/getting";

/// The files a repository tells its agents what to do with.
const INSTRUCTIONS: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

/// The most of one of them that is handed over.
const INSTRUCTIONS_TOLD: usize = 16 * 1024;

/// How long a call waits for an install that runs: under the tools' own limit.
const INSTALL_WAIT: Duration = Duration::from_secs(600);

/// How often it looks.
const LOOK: Duration = Duration::from_millis(500);

/// How often an install's script may begin: once, and once more after a host that stopped meanwhile.
const STARTS: u8 = 2;

/// Why an install whose script began that often does not run again.
const CUT_OFF: &str = "Nexus restarted twice while they were installed.";

/// Why an install does not run again beside what is left of it.
const LEFT: &str = "What is left of an install that was cut off could not be stopped.";

/// The install of a repository that arrived later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    Running,
    /// It ran to its end. With text when it changed files that the repository did not get.
    Done(Option<String>),
    /// It did not run or did not pass, with why.
    Failed(String),
}

/// An install that has not ended well yet, as it is saved. Its settings may hold an address with a password: it is kept
/// with the host's own state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Owed {
    pub(super) folder: String,
    /// The repository as it arrived. Empty until it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) began: Vec<Began>,
    /// How often the script began.
    #[serde(default)]
    pub(super) starts: u8,
    /// Why it failed. It does not run again then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) failed: Option<String>,
}

impl Owed {
    /// What a host that starts again knows of it.
    pub(super) fn known(&self) -> (String, Install) {
        let install = self.failed.clone().map_or(Install::Running, Install::Failed);
        (self.folder.clone(), install)
    }
}

/// A repository to install.
pub(crate) struct Arrived<'a> {
    dest: &'a Path,
    home: &'a Path,
    path: &'a str,
    /// The project's.
    secrets: &'a Secrets,
    /// The repository as it arrived.
    began: &'a [Began],
    /// Asked right before the script begins: false, and it must not.
    begins: &'a dyn Fn() -> bool,
}

/// Runs the Nexus default install in the repository.
pub(crate) type Installer = Arc<dyn Fn(&Arrived<'_>) -> Install + Send + Sync>;

/// Ends what is left of an install in the repository that was cut off, on a machine with this home folder. False when a
/// process of it may live.
type EndLeft = fn(&Path, &Path) -> bool;

/// One repository of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub repo: String,
    pub folder: String,
    pub branch: Option<String>,
    /// Whether it is on this computer.
    pub here: bool,
}

/// What a fetch answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got {
    pub repo: Listed,
    pub path: PathBuf,
    /// Each instructions file of the repository, by name.
    pub instructions: Vec<(&'static str, String)>,
    /// None when no install of this run is known: it was here already.
    pub install: Option<Install>,
}

/// The machine's repositories that can be fetched later.
#[derive(Clone)]
pub struct Later {
    setup: Setup,
    home: PathBuf,
    /// git's `PATH`.
    path: String,
}

impl Setup {
    /// Whether the machine clones only the project's first repository at boot. The host sets it, before
    /// [`Setup::claim`], when the agent can fetch the others later: the machine has a push grant, a project folder and
    /// no setup script of its own, which might reach into any of them.
    pub fn set_fetch_later(&self, later: bool) {
        self.inner().fetch_later = later;
    }

    pub(super) fn fetches_later(&self) -> bool {
        let inner = self.inner();
        inner.fetch_later && inner.project_folder.is_some() && !inner.siblings.is_empty()
    }

    /// Every repository of the project, primary first, when the machine fetches them later. Else none: they were all
    /// cloned at boot, and the folder itself tells what there is.
    pub fn project_repos(&self) -> Vec<RepoView> {
        if !self.fetches_later() {
            return Vec::new();
        }
        let inner = self.inner();
        let primary = inner.repo.iter().map(|repo| RepoView::of(repo, &inner.checkout));
        let others = inner
            .siblings
            .iter()
            .map(|sibling| RepoView::of(&sibling.repo, &sibling.checkout));
        primary.chain(others).collect()
    }

    /// Whether an install of a repository that arrived later runs.
    pub(crate) fn installing(&self) -> bool {
        self.inner()
            .installs
            .values()
            .any(|install| *install == Install::Running)
    }

    /// Waits until the setup does not run: an install shares its user. Blocks.
    fn wait_for_its_end(&self) {
        while self.running() {
            std::thread::sleep(LOOK);
        }
    }

    fn install_of(&self, folder: &str) -> Option<Install> {
        self.inner().installs.get(folder).cloned()
    }

    /// Notes where an install stands. One that ended well is owed no more.
    fn set_install(&self, folder: &str, install: Install) {
        let mut inner = self.inner();
        match &install {
            Install::Running => {}
            Install::Done(_) => inner.owed.retain(|owed| owed.folder != folder),
            Install::Failed(why) => owed_in(&mut inner, folder).failed = Some(why.clone()),
        }
        let ended = install != Install::Running;
        inner.installs.insert(folder.to_string(), install);
        if ended {
            save_owed(&inner);
        }
    }

    /// The repository in `folder` is owed an install, with what it was when it arrived.
    fn owe_install(&self, folder: &str, began: Vec<Began>) {
        let mut inner = self.inner();
        let owed = owed_in(&mut inner, folder);
        owed.began = began;
        owed.starts = 0;
        owed.failed = None;
        save_owed(&inner);
    }

    /// The repository in `folder` is not here: no install of it is owed.
    fn forget_install(&self, folder: &str) {
        let mut inner = self.inner();
        inner.owed.retain(|owed| owed.folder != folder);
        inner.installs.remove(folder);
        save_owed(&inner);
    }

    fn owed_install(&self, folder: &str) -> Option<Owed> {
        self.inner().owed.iter().find(|owed| owed.folder == folder).cloned()
    }

    /// The install's script begins. False when it began often enough, or when that cannot be saved: it must not begin
    /// then. A host that stops before this finds the install as it was.
    fn install_begins(&self, folder: &str) -> bool {
        let mut inner = self.inner();
        let owed = owed_in(&mut inner, folder);
        if owed.starts >= STARTS {
            return false;
        }
        owed.starts += 1;
        save_owed(&inner)
    }
}

fn owed_in<'a>(inner: &'a mut Inner, folder: &str) -> &'a mut Owed {
    let at = inner
        .owed
        .iter()
        .position(|owed| owed.folder == folder)
        .unwrap_or_else(|| {
            inner.owed.push(Owed {
                folder: folder.to_string(),
                began: Vec::new(),
                starts: 0,
                failed: None,
            });
            inner.owed.len() - 1
        });
    &mut inner.owed[at]
}

/// Whether `name` is one folder's name, and leads nowhere else.
fn one_folder(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none()
}

/// Saves the setup as it stands. False when it could not.
fn save_owed(inner: &Inner) -> bool {
    let state = match &inner.phase {
        Some(Phase::Ready { .. }) => "ready",
        Some(Phase::Failed { .. }) => "failed",
        Some(Phase::Setup) => "setup",
        // The clone saves its own, with this in it.
        Some(Phase::Cloning(_)) => return true,
        Some(Phase::Idle) | None => "withdrawn",
    };
    save(inner, state)
}

impl std::fmt::Debug for Later {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Later").finish_non_exhaustive()
    }
}

impl Later {
    pub(crate) fn new(setup: Setup, home: PathBuf, path: String) -> Later {
        Later { setup, home, path }
    }

    /// Whether `folder` is the project's folder, which holds the repositories.
    pub(crate) fn is_project(&self, folder: &Path) -> bool {
        let same = |a: &Path, b: &Path| {
            a == b
                || a.canonicalize()
                    .ok()
                    .zip(b.canonicalize().ok())
                    .is_some_and(|(a, b)| a == b)
        };
        self.setup
            .project_root(&self.home)
            .is_some_and(|root| same(&root, folder))
    }

    /// The project's repositories, and whether each is here. None when this machine cloned them all at boot.
    pub fn list(&self) -> Vec<Listed> {
        let repos = self.setup.project_repos();
        let root = self.setup.project_root(&self.home);
        repos
            .into_iter()
            .map(|view| Listed {
                here: root
                    .as_ref()
                    .is_some_and(|root| root.join(&view.folder).join(".git").is_dir()),
                repo: view.repo,
                folder: view.folder,
                branch: view.branch,
            })
            .collect()
    }

    /// The project's repository that `name` names: its folder, or `owner/name`. Nothing outside the project.
    fn named(&self, name: &str) -> Result<Listed, String> {
        let name = name.trim().trim_end_matches('/');
        let listed = self.list();
        listed
            .iter()
            .find(|each| each.folder == name || each.repo.eq_ignore_ascii_case(name))
            .cloned()
            .ok_or_else(|| {
                let names: Vec<&str> = listed.iter().map(|each| each.folder.as_str()).collect();
                format!(
                    "{name} is not a repository of this project. Its repositories are: {}.",
                    names.join(", ")
                )
            })
    }

    /// Fetches the project's repository `name` into its folder at its base branch, and starts its install. One that is
    /// here already stays as it is, and the call waits for an install of it that runs.
    pub async fn get(&self, name: &str) -> Result<Got, String> {
        self.get_with(name, default_installer()).await
    }

    /// Fetches, beside the agent, each repository of the project that `text` names with "@" and that is not here
    /// ([`mentioned`]). Answers their folders. One that fails is left to the agent's own `get_repository`.
    pub(crate) fn fetch_named(&self, text: &str) -> Vec<String> {
        let named = mentioned(text, &self.list());
        for folder in &named {
            let (later, folder) = (self.clone(), folder.clone());
            nexus_task::spawn(async move {
                if let Err(why) = later.get(&folder).await {
                    eprintln!("nexus-workbench: a repository that the message names did not arrive: {why}");
                }
            });
        }
        named
    }

    pub(crate) async fn get_with(&self, name: &str, installer: Installer) -> Result<Got, String> {
        let repo = self.named(name)?;
        let root = self
            .setup
            .project_root(&self.home)
            .ok_or("This machine has no project folder.")?;
        let dest = root.join(&repo.folder);
        // The clone and its install are one task of their own: a call that the agent drops never cuts them off.
        let (told, cloned) = tokio::sync::oneshot::channel();
        let (later, wanted, at) = (self.clone(), repo.clone(), dest.clone());
        nexus_task::spawn(async move {
            let (clone, wanted_too) = (later.clone(), wanted.clone());
            let cloned = nexus_task::spawn_blocking(move || clone.clone_into(&wanted_too, &root))
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            let new = matches!(cloned, Ok(true));
            let _ = told.send(cloned);
            if new {
                later.install(&wanted.folder, at, installer).await;
            }
        });
        if !cloned.await.map_err(|_| "The fetch stopped.".to_string())?? {
            let asked = Instant::now();
            while self.setup.install_of(&repo.folder) == Some(Install::Running) && asked.elapsed() < INSTALL_WAIT {
                tokio::time::sleep(LOOK).await;
            }
        }
        Ok(Got {
            instructions: instructions(&dest),
            install: self.setup.install_of(&repo.folder),
            repo: Listed { here: true, ..repo },
            path: dest,
        })
    }

    /// Clones `repo` into its folder in `root`, and notes that its install runs. False when it is there already. One
    /// clone at a time.
    fn clone_into(&self, repo: &Listed, root: &Path) -> Result<bool, String> {
        let lock = self.setup.inner().fetch_lock.clone();
        let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if root.join(&repo.folder).join(".git").is_dir() {
            return Ok(false);
        }
        let checkout = super::Checkout {
            folder: Some(repo.folder.clone()),
            branch: repo.branch.clone(),
        };
        let plan = plan_at(&repo.repo, &checkout)?;
        let dest = clone::destination(&root.to_string_lossy(), &plan.name, &self.home)?;
        let staging = self.home.join(STAGING).join(&plan.name);
        clone::remove_clone(&staging);
        std::fs::create_dir_all(self.home.join(STAGING))
            .map_err(|error| format!("Could not make a folder for the clone: {error}"))?;
        // Before it arrives: a host that stops right after finds the install owed.
        self.setup.owe_install(&repo.folder, Vec::new());
        if let Err(why) = clone::clone_into_place(&plan, &staging, &dest, &self.path) {
            self.setup.forget_install(&repo.folder);
            return Err(not_fetched(&repo.repo, &why));
        }
        // Before the agent works in it.
        let arrived = clone::as_they_are(&[dest.as_path()], &self.path);
        self.setup.owe_install(&repo.folder, arrived);
        // Before the lock goes: whoever finds the folder next finds the install too.
        self.setup.set_install(&repo.folder, Install::Running);
        Ok(true)
    }

    /// Installs what arrived at `dest`, after the machine's setup and any other install are over: they share the
    /// setup's user. Answers why it failed.
    async fn install(&self, folder: &str, dest: PathBuf, installer: Installer) -> Option<String> {
        let secrets = self.setup.project_secrets(crate::project_env::Phase::Setup).await;
        let (setup, home, path) = (self.setup.clone(), self.home.clone(), self.path.clone());
        let name = folder.to_string();
        let ran = nexus_task::spawn_blocking(move || {
            let secrets = match secrets {
                Ok(secrets) => secrets,
                Err(why) => return Install::Failed(format!("Could not get the project's secrets: {why}")),
            };
            let lock = setup.inner().install_lock.clone();
            let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            setup.wait_for_its_end();
            let mut began = setup.owed_install(&name).map(|owed| owed.began).unwrap_or_default();
            if began.is_empty() {
                began = clone::as_they_are(&[dest.as_path()], &path);
            }
            installer(&Arrived {
                dest: &dest,
                home: &home,
                path: &path,
                secrets: &secrets,
                began: &began,
                begins: &|| setup.install_begins(&name),
            })
        })
        .await
        .unwrap_or_else(|error| Install::Failed(error.to_string()));
        self.setup.set_install(folder, ran.clone());
        match ran {
            Install::Failed(why) => Some(why),
            Install::Running | Install::Done(_) => None,
        }
    }

    /// The installs that a host which stopped left unfinished: each repository's folder, and where it is. Called once,
    /// when the host starts. One whose repository did not arrive is owed no more.
    pub(crate) fn cut_off(&self) -> Vec<(String, PathBuf)> {
        let owed = self.setup.inner().owed.clone();
        let root = self.setup.project_root(&self.home);
        let mut cut_off = Vec::new();
        for Owed { folder, failed, .. } in owed {
            let dest = root
                .as_ref()
                .filter(|_| one_folder(&folder))
                .map(|root| root.join(&folder))
                .filter(|dest| dest.join(".git").is_dir());
            match dest {
                Some(dest) if failed.is_none() => cut_off.push((folder, dest)),
                Some(_) => {}
                None => self.setup.forget_install(&folder),
            }
        }
        cut_off
    }

    /// Runs an install of [`Later::cut_off`] again, when its script may begin once more. Answers why the
    /// repository's dependencies are not installed, when they are not.
    pub(crate) async fn install_again(&self, folder: &str, dest: PathBuf) -> Option<String> {
        self.install_again_with(folder, dest, default_installer(), clone::setup_cut_off)
            .await
    }

    async fn install_again_with(
        &self,
        folder: &str,
        dest: PathBuf,
        installer: Installer,
        end_left: EndLeft,
    ) -> Option<String> {
        let (setup, home, at) = (self.setup.clone(), self.home.clone(), dest.clone());
        let ended = nexus_task::spawn_blocking(move || {
            let lock = setup.inner().install_lock.clone();
            let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            setup.wait_for_its_end();
            end_left(&at, &home)
        })
        .await
        .unwrap_or(false);
        let spent = self
            .setup
            .owed_install(folder)
            .is_some_and(|owed| owed.starts >= STARTS);
        let why = match (ended, spent) {
            (false, _) => LEFT,
            (true, true) => CUT_OFF,
            (true, false) => {
                eprintln!("nexus-workbench: the install of {folder} was cut off, and runs again");
                return self.install(folder, dest, installer).await;
            }
        };
        self.setup.set_install(folder, Install::Failed(why.into()));
        Some(why.into())
    }
}

/// What the agent hears when the install of the repository in `folder` was cut off and did not end well after that.
/// Why is not in it: that may hold the script's own words. `get_repository` gives them.
pub(crate) fn not_installed_note(folder: &str) -> String {
    format!(
        "Nexus restarted while the dependencies of `{folder}/` were being installed, and they are not installed now. \
         Install what the task needs there yourself. `get_repository` with the name `{folder}` says why."
    )
}

/// The same for the person, as a row of session `thread_id`.
pub(crate) fn not_installed_row(thread_id: &str, folder: &str, why: &str) -> WbEvent {
    WbEvent::Setup {
        id: format!("install_{folder}_{thread_id}"),
        command: format!("The install of {folder}"),
        status: SetupStatus::Failed,
        output: format!("Nexus restarted while the dependencies were being installed. They are not installed: {why}"),
        exit_code: None,
        duration_ms: None,
    }
}

/// The folders of the repositories in `list`, not here yet, that `text` names: `@web`, `@acme/web`, or a file in one
/// (`@web/src/a.rs`, `@"web/a b.md"`). An "@" inside a word, as in an address, names nothing.
pub(super) fn mentioned(text: &str, list: &[Listed]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices('@') {
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace() && !"([{".contains(c))
        {
            continue;
        }
        let rest = &text[at + 1..];
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        let end = rest
            .find(|c: char| !c.is_alphanumeric() && !"-_./".contains(c))
            .unwrap_or(rest.len());
        let word = rest[..end].trim_end_matches(['.', '/']);
        let named = list.iter().find(|each| {
            [each.repo.as_str(), each.folder.as_str()].iter().any(|name| {
                word.get(..name.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(name))
                    && matches!(word[name.len()..].chars().next(), None | Some('/'))
            })
        });
        if let Some(each) = named.filter(|each| !each.here && !found.contains(&each.folder)) {
            found.push(each.folder.clone());
        }
    }
    found
}

/// What the agent is told of the repositories that the message names and that are fetched now.
pub(crate) fn fetching_note(folders: &[String]) -> Option<String> {
    let folders: Vec<String> = folders.iter().map(|folder| format!("`{folder}/`")).collect();
    (!folders.is_empty()).then(|| {
        format!(
            "Nexus fetches {} now, because the message names it. Call `get_repository` with the folder name to wait \
             for it before you read it.",
            folders.join(", ")
        )
    })
}

/// Why `repo` did not arrive, for the agent. The hint for a person's own computer, to sign in with `gh`, says
/// nothing on a cloud machine: there Gateway hands git the person's GitHub access.
pub(super) fn not_fetched(repo: &str, why: &str) -> String {
    if why.contains("`gh auth login`") {
        format!(
            "Could not get {repo}: GitHub gave no access to it. The person may not be able to read it, or it no \
             longer exists. Tell them; do not ask them for a token."
        )
    } else {
        format!("Could not get {repo}: {why}")
    }
}

/// The Nexus default script, in copies of the repository while the agent works in it.
fn default_installer() -> Installer {
    Arc::new(|arrived: &Arrived<'_>| {
        const APART: &str = "This machine cannot run the install beside you.";
        let Arrived {
            dest,
            home,
            path,
            secrets,
            began,
            begins,
        } = *arrived;
        if began.is_empty() {
            return Install::Failed(APART.into());
        }
        if let Err(why) = install_script(dest, crate::default_setup::SCRIPT) {
            return Install::Failed(why);
        }
        let mut report = clone::RunReport::default();
        let name = clone::DEFAULT_SETUP_NAME;
        match clone::setup_again(dest, &[], name, home, path, secrets, began, begins, &mut report) {
            None => Install::Failed(APART.into()),
            Some(Err(why)) => Install::Failed(why),
            Some(Ok(())) => Install::Done(report.changes.filter(|changes| !changes.is_empty()).map(|mut changes| {
                changes.make_plain();
                changes.for_agent()
            })),
        }
    })
}

/// The instructions files at the root of the repository at `dest`, each cut when long. A link that leads out of the
/// repository is left alone: the repository chose it.
fn instructions(dest: &Path) -> Vec<(&'static str, String)> {
    let Ok(root) = dest.canonicalize() else {
        return Vec::new();
    };
    let mut found: Vec<(&'static str, String)> = Vec::new();
    for name in INSTRUCTIONS {
        let Ok(file) = root.join(name).canonicalize() else {
            continue;
        };
        if !file.starts_with(&root) || !file.is_file() {
            continue;
        }
        let Ok(mut text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if text.len() > INSTRUCTIONS_TOLD {
            text.truncate(text.floor_char_boundary(INSTRUCTIONS_TOLD));
            text.push_str("\n[cut: read the file for the rest]");
        }
        if !found.iter().any(|(_, known)| *known == text) {
            found.push((name, text));
        }
    }
    found
}

impl Got {
    /// What the agent is told.
    pub fn for_agent(&self) -> String {
        let Listed {
            repo, folder, branch, ..
        } = &self.repo;
        let branch = branch.as_deref().map_or_else(
            || "its default branch".to_string(),
            |branch| format!("base branch `{branch}`"),
        );
        let mut text = format!(
            "{repo} is in `{}` (folder `{folder}`), from {branch}.",
            self.path.display()
        );
        match &self.install {
            Some(Install::Running) => text.push_str(
                "\nIts dependencies install now. Read and change code meanwhile. Call this tool again for this \
                 repository to wait for the install before you build or test it.",
            ),
            Some(Install::Done(changes)) => {
                text.push_str("\nIts dependency install has run. A tool that is missing is not an error there.");
                if let Some(changes) = changes {
                    text.push('\n');
                    text.push_str(changes);
                }
            }
            Some(Install::Failed(why)) => text.push_str(&format!(
                "\nIts dependencies are not installed: {why} Install what the task needs yourself."
            )),
            None => {}
        }
        for (name, content) in &self.instructions {
            text.push_str(&format!(
                "\n\n{repo}'s {name}. Follow it for work in this repository.\n{}",
                quoted(content)
            ));
        }
        text
    }
}

/// `content` in a fence that nothing in it ends.
fn quoted(content: &str) -> String {
    let longest = content.split(|c| c != '`').map(str::len).max().unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{content}\n{fence}")
}

#[cfg(all(test, unix))]
#[path = "later_tests.rs"]
mod tests;
