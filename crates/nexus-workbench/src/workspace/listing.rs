//! What is below a folder, kept while its pages go out. A list of 25,000 files has 25 pages or more, and git takes
//! seconds to find the new files of a large folder: that happens once, for the first page.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::files::Candidate;

/// How long a list waits for its next page. After that, the page reads the folder again.
const KEPT_FOR: Duration = Duration::from_secs(10);

/// The session's folder, and the folder in it that is listed.
pub(super) type Key = (PathBuf, String);

type Lists = HashMap<Key, (Instant, Arc<Vec<Candidate>>)>;

static LISTS: LazyLock<Mutex<Lists>> = LazyLock::new(Mutex::default);

fn lists() -> MutexGuard<'static, Lists> {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the page before found.
pub(super) fn kept(key: &Key) -> Option<Arc<Vec<Candidate>>> {
    let (at, all) = lists().remove(key)?;
    (at.elapsed() < KEPT_FOR).then_some(all)
}

/// Keeps `all` for the next page, and lets go of every list that waited too long.
pub(super) fn keep(key: Key, all: Arc<Vec<Candidate>>) {
    let mut lists = lists();
    lists.retain(|_, (at, _)| at.elapsed() < KEPT_FOR);
    lists.insert(key, (Instant::now(), all));
}
