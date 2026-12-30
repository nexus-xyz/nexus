//! Makes the copy of a project that new cloud machines start from: every repository cloned at its default branch, and
//! the project's setup done. Gateway runs this once on a machine that belongs to nobody (`nexus-host project-copy`),
//! then saves that machine's disk. Nobody signs in there.
//!
//! The clones and the setup are the ones of a machine's own start ([`super::run`]), so a copy holds what a start would
//! have made: the setup runs as its own user, with the organization's and the project's secrets and no person's.
//!
//! What the copy holds is in [`MARKER`], written last: a disk without it holds no copy. Any repository that cannot be
//! had and any setup that fails means no copy. The clones stay shallow: the machine that starts from the copy fetches
//! the history.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use super::{Changes, Setup, Sibling, SiblingAuth, Start, TokenError, TokenSource};
use crate::clone::{Checkout, GithubAuth};
use crate::git;
use crate::project_env::Secrets;

/// Under the home folder: what the copy on this disk holds ([`Copy`]).
pub const MARKER: &str = ".nexus/warm/project.json";

/// Under the home folder: the setup's state while the copy is made.
const STATE: &str = ".nexus/warm/making.json";

/// The form of [`Copy`]. A machine takes no copy of another form.
pub const VERSION: u32 = 1;

/// What to make a copy of, as Gateway writes it on standard input.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    /// The project's, primary first.
    repositories: Vec<OrderedRepo>,
    /// The project's folder under the home folder. None: the repositories go in the home folder.
    #[serde(default)]
    folder: Option<String>,
    /// The project's setup script. None: the Nexus default.
    #[serde(default)]
    script: Option<String>,
    /// The organization's and the project's, for the setup script alone.
    #[serde(default)]
    secrets: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct OrderedRepo {
    /// GitHub's `owner/name`.
    repo: String,
    /// Its folder. None: the repository's name.
    #[serde(default)]
    folder: Option<String>,
    /// A GitHub App token that may only read this repository.
    token: String,
}

/// A copy, as [`MARKER`] tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    pub version: u32,
    /// The project's folder under the home folder.
    pub folder: Option<String>,
    /// The project's setup script that ran. None: the Nexus default.
    pub script: Option<String>,
    /// Primary first.
    pub repositories: Vec<Copied>,
    /// What the setup changed that the repositories did not get: the first session of a machine is told.
    pub changes: Option<Changes>,
}

/// One repository of a copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    pub repo: String,
    /// Its folder's name.
    pub folder: String,
    /// The commit it is at.
    pub commit: String,
    /// What the setup made in it, from its folder: all that git does not track. A folder ends with `/`.
    pub made: Vec<String>,
}

/// A repository's token, already here.
struct Given(String);

impl TokenSource for Given {
    fn token(&self) -> BoxFuture<'static, Result<String, TokenError>> {
        let token = self.0.clone();
        Box::pin(async move { Ok(token) })
    }
}

/// Clones the project and runs its setup, given where they start.
type Run<'a> = &'a dyn Fn(&Setup, &str, &[SiblingAuth], Start, GithubAuth) -> Result<PathBuf, String>;

/// Makes the copy `order` tells of in `home`, with git's `path`. It blocks for as long as the setup takes, and asks
/// `runtime` for the tokens. An error says why there is no copy, with no secret in it.
pub fn make(order: Order, home: &Path, path: &str, runtime: &tokio::runtime::Handle) -> Result<Copy, String> {
    let secrets = Secrets::new(order.secrets.iter().cloned());
    let made = make_with(&order, home, runtime, &|setup, repo, siblings, start, auth| {
        super::run(
            setup,
            repo,
            siblings,
            start,
            home,
            path,
            Some(auth),
            &|_| false,
            &|| Ok(secrets.clone()),
            &|_| {},
        )
    });
    // Whatever the end: nothing of the setup's lives on in the machine that is saved.
    #[cfg(target_os = "linux")]
    crate::setup_user::end_all().map_err(|why| format!("The setup's processes could not be ended: {why}"))?;
    made.map_err(|why| secrets.redact(&why))
}

fn make_with(order: &Order, home: &Path, runtime: &tokio::runtime::Handle, run: Run) -> Result<Copy, String> {
    let marker = home.join(MARKER);
    if std::fs::symlink_metadata(&marker).is_ok() {
        return Err("This disk holds a copy already.".into());
    }
    let (primary, others) = order.repositories.split_first().ok_or("No repository was named.")?;
    let auth = GithubAuth::new(&primary.token).ok_or("The first repository's token has an unexpected shape.")?;
    let at = |repo: &OrderedRepo| Checkout {
        folder: repo.folder.clone(),
        branch: None,
    };
    let setup = Setup::default();
    setup.leave_history();
    setup.set_checkout(at(primary));
    setup.set_script(order.script.clone());
    setup.set_project_folder(order.folder.clone());
    if setup.project_root(home).is_none() && order.folder.is_some() {
        return Err("The project's folder is not one plain folder name.".into());
    }
    setup.set_siblings(
        others
            .iter()
            .map(|repo| Sibling {
                repo: repo.repo.clone(),
                token: Arc::new(Given(repo.token.clone())),
                checkout: at(repo),
            })
            .collect(),
    );
    let state = home.join(STATE);
    // A state from an earlier try would leave its work half done here.
    let _ = std::fs::remove_file(&state);
    let token = Arc::new(Given(primary.token.clone()));
    let start = setup
        .claim(&primary.repo, state.clone(), token, home)
        .ok_or("The copy could not be started.")?;
    let siblings = super::sibling_auths(&setup.siblings(), runtime);
    let ran = run(&setup, &primary.repo, &siblings, start, auth);
    let _ = std::fs::remove_file(&state);
    let dest = ran?;
    if let Some(out) = setup.left_out().first() {
        return Err(format!("{} could not be cloned: {}", out.repo, out.reason));
    }
    // The script is written again for each run.
    super::remove_script(&dest)?;
    let root = setup.project_root(home).unwrap_or_else(|| home.to_path_buf());
    let mut repositories = Vec::new();
    for repo in &order.repositories {
        let folder = super::RepoView::of(&repo.repo, &at(repo)).folder;
        repositories.push(look(&repo.repo, &root.join(&folder), folder)?);
    }
    let copy = Copy {
        version: VERSION,
        folder: order.folder.clone(),
        script: setup.script(),
        repositories,
        changes: setup.untold_changes(),
    };
    let text = serde_json::to_string_pretty(&copy).map_err(|error| error.to_string())?;
    crate::private_fs::write(&marker, format!("{text}\n").as_bytes())
        .map_err(|error| format!("Could not write what the copy holds: {error}"))?;
    Ok(copy)
}

/// What is in the clone of `repo` at `dest`.
fn look(repo: &str, dest: &Path, folder: String) -> Result<Copied, String> {
    let ask = |args: &[&str]| {
        git::git_untrimmed(dest, args, &[]).map_err(|why| format!("Could not read {repo}'s copy: {why}"))
    };
    let commit = ask(&["rev-parse", "HEAD"])?.trim().to_string();
    let mut made = Vec::new();
    for ignored in [false, true] {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--directory"];
        if ignored {
            args.push("--ignored");
        }
        made.extend(
            ask(&args)?
                .split('\0')
                .filter(|name| !name.is_empty())
                .map(String::from),
        );
    }
    made.sort();
    made.dedup();
    Ok(Copied {
        repo: repo.to_string(),
        folder,
        commit,
        made,
    })
}

#[cfg(all(test, unix))]
#[path = "project_copy_tests.rs"]
pub(super) mod tests;
