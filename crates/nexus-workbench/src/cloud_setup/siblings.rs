//! The project's other repositories, cloned beside the primary at the same time ([`clone_siblings`]).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{Fetch, PARENT, Setup, SiblingAuth, plan_at};
use crate::clone::{self, GithubAuth, Progress};

/// How many clones run at the same time: enough for a usual project, few enough for a small machine's network.
pub(super) const AT_ONCE: usize = 4;

/// One sibling ready to clone: its plan, folder and token.
struct Job<'a> {
    index: usize,
    repo: &'a str,
    plan: clone::Plan,
    dest: PathBuf,
    auth: &'a GithubAuth,
}

/// Clones the project's other repositories beside the primary, at most [`AT_ONCE`] at the same time. Each folder is
/// saved before git starts. One that fails is left out with why, in the siblings' order, and the others go on.
pub(super) fn clone_siblings(setup: &Setup, siblings: &[SiblingAuth], home: &Path, path: &str, fetch: Fetch) {
    let mut failed: Vec<Option<String>> = vec![None; siblings.len()];
    let mut jobs = VecDeque::new();
    let mut folders = HashSet::new();
    for (index, sibling) in siblings.iter().enumerate() {
        match prepare(setup, index, sibling, home, &mut folders) {
            Ok(job) => jobs.push_back(job),
            Err(reason) => failed[index] = Some(reason),
        }
    }
    let queue = Mutex::new(jobs);
    let results = Mutex::new(Vec::new());
    let running = Running::new(setup);
    let workers = AT_ONCE.min(siblings.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    // Taken alone: the queue's lock must not stay held while git runs.
                    let next = lock(&queue).pop_front();
                    let Some(job) = next else { break };
                    let result = running.clone_one(&job, path, fetch);
                    lock(&results).push((job.index, result));
                }
            });
        }
    });
    for (index, result) in results.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner()) {
        if let Err(reason) = result {
            failed[index] = Some(reason);
        }
    }
    for (sibling, reason) in siblings.iter().zip(failed) {
        if let Some(reason) = reason {
            setup.leave_out(&sibling.repo, reason);
        }
    }
}

/// Checks a sibling and chooses its folder, saved before any clone starts. A folder that an earlier sibling took is
/// taken: that sibling is left out, as when it cloned after the other.
fn prepare<'a>(
    setup: &Setup,
    index: usize,
    sibling: &'a SiblingAuth,
    home: &Path,
    folders: &mut HashSet<PathBuf>,
) -> Result<Job<'a>, String> {
    let repo = sibling.repo.as_str();
    let plan = plan_at(repo, &sibling.checkout)?;
    let auth = sibling.auth.as_ref().map_err(String::clone)?;
    let dest = clone::destination(PARENT, &plan.name, home)?;
    if !folders.insert(dest.clone()) {
        return Err(format!(
            "{} already exists. Open it with Add project, or choose another folder.",
            dest.display()
        ));
    }
    setup.sibling_at(&dest);
    Ok(Job {
        index,
        repo,
        plan,
        dest,
        auth,
    })
}

/// The clones that run now, so that the progress tells the truth: git's own progress while one runs, and the
/// repositories' names while several run.
struct Running<'a> {
    setup: &'a Setup,
    repos: Mutex<Vec<String>>,
}

impl<'a> Running<'a> {
    fn new(setup: &'a Setup) -> Self {
        Running {
            setup,
            repos: Mutex::new(Vec::new()),
        }
    }

    fn clone_one(&self, job: &Job, path: &str, fetch: Fetch) -> Result<(), String> {
        self.start(job.repo);
        let report = |progress: Progress| self.report(progress);
        let result = fetch(&job.plan, &job.dest, path, job.auth, &report);
        self.stop(job.repo);
        result
    }

    fn start(&self, repo: &str) {
        let mut repos = lock(&self.repos);
        repos.push(repo.to_string());
        self.setup.progress(Progress::stage(&cloning(&repos)));
    }

    fn stop(&self, repo: &str) {
        let mut repos = lock(&self.repos);
        if let Some(at) = repos.iter().position(|running| running == repo) {
            repos.remove(at);
        }
        if !repos.is_empty() {
            self.setup.progress(Progress::stage(&cloning(&repos)));
        }
    }

    /// git's progress goes through only while its clone is the one that runs.
    fn report(&self, progress: Progress) {
        let repos = lock(&self.repos);
        if repos.len() == 1 {
            self.setup.progress(progress);
        }
    }
}

/// "Cloning acme/api", or "Cloning acme/api, acme/docs" while several run.
fn cloning(repos: &[String]) -> String {
    format!("Cloning {}", repos.join(", "))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[path = "siblings_tests.rs"]
mod tests;
