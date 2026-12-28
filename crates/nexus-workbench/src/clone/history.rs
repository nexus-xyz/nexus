//! Which sign-in a machine's own setup's history fetch uses, once the setup gives its clones back (#2329).
//!
//! The fetch asks Gateway for a new token for the repository that cloned into the folder ([`TokenSource`]), off the
//! readiness path: the token the clone got may have run out during a long setup, and a host that restarted has none.
//! The clone's own token is not kept for this: a project may have many repositories, and each kept token would live
//! in memory through the whole setup. A failed ask is made again instead ([`ASK_AGAIN`]).
//! A withdrawn grant is a stop for every machine token, and is not asked again. With no machine token, the fetch signs
//! in as the machine's other clones do: through the push grant's helper when the machine has one
//! ([`push_grant_helper`]), else with the person's GitHub CLI sign-in.
//!
//! The setup's grant ends once the project is ready (`TokenSource::done`). That end waits for the asks that started,
//! at most [`ASKS_WAIT`] ([`tokens_asked`]), so a fetch is not refused a token because the grant ended first.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::GithubAuth;
use crate::cloud_setup::{TokenError, TokenSource};

/// How long the setup's grant waits for the history fetches' asks before it ends.
pub const ASKS_WAIT: Duration = Duration::from_secs(20);

/// The waits before an ask that failed is made again. Together shorter than [`ASKS_WAIT`], so the grant still stands.
#[cfg(not(test))]
const ASK_AGAIN: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(6)];
#[cfg(test)]
const ASK_AGAIN: [Duration; 3] = [Duration::from_millis(5); 3];

/// git's helper for github.com through the machine's push grant (`nexus-host git-credential`), when it has one.
static PUSH_HELPER: Mutex<Option<String>> = Mutex::new(None);

/// How many history fetches wait for their token from Gateway now.
static ASKING: Mutex<usize> = Mutex::new(0);

/// Sets git's helper for github.com through the machine's push grant (git's `!command` form), or None without one. A
/// history fetch with no machine token signs in with it instead of the person's GitHub CLI sign-in.
pub fn push_grant_helper(helper: Option<String>) {
    if let Ok(mut slot) = PUSH_HELPER.lock() {
        *slot = helper;
    }
}

pub(super) fn push_helper() -> Option<String> {
    PUSH_HELPER.lock().ok().and_then(|slot| slot.clone())
}

/// Waits until no history fetch waits for its token, at most `limit`. Readiness never waits for this: only the end of
/// the setup's grant does.
pub async fn tokens_asked(limit: Duration) {
    let until = Instant::now() + limit;
    while asking() > 0 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn asking() -> usize {
    ASKING.lock().map(|count| *count).unwrap_or(0)
}

/// Counts one ask while it lives.
struct Asking;

impl Asking {
    fn start() -> Asking {
        if let Ok(mut count) = ASKING.lock() {
            *count += 1;
        }
        Asking
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if let Ok(mut count) = ASKING.lock() {
            *count = count.saturating_sub(1);
        }
    }
}

/// A machine token for a history fetch, asked with `ask`: a failed ask is made again after each wait of [`ASK_AGAIN`].
/// None after a withdrawal, or when every ask failed.
pub(super) fn new_token(ask: impl Fn() -> Result<String, TokenError>) -> Option<GithubAuth> {
    let mut waits = ASK_AGAIN.iter();
    loop {
        match ask() {
            Ok(token) => {
                let auth = GithubAuth::new(&token);
                if auth.is_none() {
                    eprintln!("nexus-workbench: Gateway's token for the history has an unexpected shape");
                }
                return auth;
            }
            Err(TokenError::Withdrawn(why)) => {
                eprintln!("nexus-workbench: the history is fetched with no token of the setup's: {why}");
                return None;
            }
            Err(TokenError::Failed(why)) => {
                eprintln!("nexus-workbench: no new token for the history: {why}");
                std::thread::sleep(*waits.next()?);
            }
        }
    }
}

/// One clone of a setup: its folder, the repository (`owner/name`) that cloned into it, and that repository's token
/// source.
#[derive(Clone)]
pub struct HistoryToken {
    pub folder: PathBuf,
    pub repo: String,
    pub source: Arc<dyn TokenSource>,
}

/// The token sources of a setup's clones, by folder: each folder's is the source of the repository that cloned into it,
/// never another that wanted the same folder.
#[derive(Clone, Default)]
pub struct HistoryTokens(pub(super) Vec<HistoryToken>);

impl HistoryTokens {
    pub fn new(tokens: Vec<HistoryToken>) -> Self {
        Self(tokens)
    }

    pub(crate) fn of(&self, folder: &Path) -> Option<&HistoryToken> {
        self.0.iter().find(|token| token.folder == folder)
    }
}

/// Whether `urls` (git's `remote get-url --all origin`) is GitHub's https URL of `repo` alone: the one remote a token for
/// `repo` may go to.
pub(super) fn origin_is(urls: &str, repo: &str) -> bool {
    let mut lines = urls.lines();
    let (Some(url), None) = (lines.next(), lines.next()) else {
        return false;
    };
    let Some(path) = url.trim().strip_prefix("https://github.com/") else {
        return false;
    };
    path.strip_suffix(".git").unwrap_or(path).eq_ignore_ascii_case(repo)
}

/// Asks `source` for a new token on a thread of its own, then fetches `dest`'s history with it ([`new_token`]).
/// Without a runtime to ask on (a test with none), the fetch goes on with none.
pub(super) fn ask_then_deepen(dest: PathBuf, path: String, github_https: bool, source: Arc<dyn TokenSource>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return super::spawn_deepen(dest, path, github_https, None);
    };
    let asking = Asking::start();
    std::thread::spawn(move || {
        let auth = new_token(|| runtime.block_on(source.token()));
        drop(asking);
        super::spawn_deepen(dest, path, github_https, auth);
    });
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
