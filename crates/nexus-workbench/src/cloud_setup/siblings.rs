//! The project's repositories, cloned at the same time: the primary first, the others beside it ([`clone_together`]).
//!
//! Each clone asks for its own token just before git starts and drops it when git ends, so no more than [`AT_ONCE`]
//! tokens are in memory at once.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{AskToken, Fetch, Setup, SiblingAuth, plan_at};
use crate::clone::{self, Progress};

/// How many clones run at the same time, the primary's included: enough for a usual project, few enough for a small
/// machine's network.
pub(super) const AT_ONCE: usize = 4;

/// Where the repositories go, and how they are cloned.
#[derive(Clone, Copy)]
pub(super) struct Place<'a> {
    /// `~` or `~/<project folder>`.
    pub(super) parent: &'a str,
    pub(super) home: &'a Path,
    /// git's `PATH`.
    pub(super) path: &'a str,
}

/// One sibling with its plan and who to ask for its token.
struct Job<'a> {
    index: usize,
    repo: &'a str,
    plan: clone::Plan,
    ask: &'a AskToken,
}

/// The clones of one run.
pub(super) struct Clones<'a> {
    setup: &'a Setup,
    place: Place<'a>,
    fetch: Fetch<'a>,
    /// Set when the primary failed: git is killed and nothing more starts.
    stop: &'a AtomicBool,
    queue: Mutex<VecDeque<Vec<Job<'a>>>>,
    /// Why each sibling is left out, in their order.
    failed: Mutex<Vec<Option<String>>>,
    /// The folders whose clone is done.
    done: Mutex<Vec<PathBuf>>,
    running: Running<'a>,
    began: Instant,
    /// How many repositories the project has.
    total: usize,
}

/// Runs `primary`, which clones the primary into the folder `taken`, and clones the project's other repositories beside
/// it, at most [`AT_ONCE`] at the same time. `primary` calls what it is handed once its folder is saved: only then do
/// the others start, so a restart always finds the primary's folder in the saved state.
///
/// Siblings with one folder clone one after another, in their order: a later one finds the folder taken only when an
/// earlier clone is there. The primary's folder is never a sibling's. Each folder is saved before git starts. One that
/// fails is left out with why, in the siblings' order, and the others go on. When the primary fails, clones that run
/// are stopped, and no sibling's folder stays.
pub(super) fn clone_together<T>(
    setup: &Setup,
    siblings: &[SiblingAuth],
    taken: &str,
    place: Place,
    fetch: Fetch,
    stop: &AtomicBool,
    primary: impl FnOnce(&Clones, &dyn Fn()) -> Result<T, String>,
) -> Result<T, String> {
    let mut failed: Vec<Option<String>> = vec![None; siblings.len()];
    let mut groups: Vec<Vec<Job>> = Vec::new();
    for (index, sibling) in siblings.iter().enumerate() {
        match job(index, sibling, taken) {
            Ok(job) => match groups.iter_mut().find(|group| group[0].plan.name == job.plan.name) {
                Some(group) => group.push(job),
                None => groups.push(vec![job]),
            },
            Err(reason) => failed[index] = Some(reason),
        }
    }
    // The primary's thread is one of them: it goes on with the siblings once the primary is there.
    let others = (AT_ONCE - 1).min(groups.len());
    let publish = |progress| setup.progress(progress);
    let clones = Clones {
        setup,
        place,
        fetch,
        stop,
        queue: Mutex::new(VecDeque::from(groups)),
        failed: Mutex::new(failed),
        done: Mutex::new(Vec::new()),
        running: Running::new(&publish),
        began: Instant::now(),
        total: siblings.len() + 1,
    };
    let clones = &clones;
    let result = std::thread::scope(|scope| {
        let started = Cell::new(false);
        let start = || {
            if !started.replace(true) {
                for _ in 0..others {
                    scope.spawn(move || clones.work());
                }
            }
        };
        let result = primary(clones, &start);
        if result.is_ok() {
            start();
            clones.work();
        } else {
            stop.store(true, Ordering::SeqCst);
        }
        result
    });
    if result.is_err() {
        // Try again clones them all: a folder that stayed would be in its way.
        for folder in lock(&clones.done).iter() {
            clone::remove_clone(folder);
        }
        setup.clear_siblings();
        return result;
    }
    for (sibling, reason) in siblings.iter().zip(lock(&clones.failed).drain(..)) {
        if let Some(reason) = reason {
            setup.leave_out(&sibling.repo, reason);
        }
    }
    result
}

/// A sibling's plan and who to ask for its token, or why it has none. Checked before any clone starts.
fn job<'a>(index: usize, sibling: &'a SiblingAuth, taken: &str) -> Result<Job<'a>, String> {
    let repo = sibling.repo.as_str();
    let plan = plan_at(repo, &sibling.checkout)?;
    if plan.name == taken {
        return Err(format!(
            "The project's first repository already uses the folder {taken}."
        ));
    }
    Ok(Job {
        index,
        repo,
        plan,
        ask: &sibling.auth,
    })
}

impl Clones<'_> {
    /// Clones what waits, until nothing does or the clones are stopped.
    fn work(&self) {
        loop {
            // Taken alone: the queue's lock must not stay held while git runs.
            let next = lock(&self.queue).pop_front();
            let Some(group) = next else { break };
            for job in group {
                if self.stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Err(reason) = self.sibling(&job) {
                    lock(&self.failed)[job.index] = Some(reason);
                }
            }
        }
    }

    /// Clones one sibling into its folder, saved before git starts.
    fn sibling(&self, job: &Job) -> Result<(), String> {
        let Place { parent, home, path } = self.place;
        let asked = Instant::now();
        let auth = (job.ask)()?;
        let token = asked.elapsed();
        let dest = clone::destination(parent, &job.plan.name, home)?;
        self.setup.sibling_at(&dest);
        self.running.start(job.repo);
        let report = |progress: Progress| self.running.report(job.repo, progress);
        let result = self.timed(job.index + 2, Some(token), || {
            (self.fetch)(&job.plan, &dest, path, &auth, &report)
        });
        drop(auth);
        self.running.stop(job.repo);
        if result.is_ok() {
            lock(&self.done).push(dest.clone());
            // Only the clone that took the folder: a sibling that found it taken never names it.
            self.setup.cloned_into(&dest, job.repo);
        }
        result
    }

    /// Clones the primary with `clone`, which gets where to tell git's progress.
    pub(super) fn primary(
        &self,
        repo: &str,
        clone: impl FnOnce(&dyn Fn(Progress)) -> Result<(), String>,
    ) -> Result<(), String> {
        self.running.join(repo);
        let report = |progress: Progress| self.running.report(repo, progress);
        let result = self.timed(1, None, || clone(&report));
        self.running.stop(repo);
        result
    }

    /// Runs one clone and logs how long it took.
    fn timed(
        &self,
        number: usize,
        token: Option<Duration>,
        clone: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let since = self.began.elapsed();
        let started = Instant::now();
        let result = clone();
        let took = Took {
            number,
            total: self.total,
            since,
            token,
            clone: started.elapsed(),
            done: result.is_ok(),
        };
        eprintln!("nexus-workbench: setup: {took}");
        result
    }
}

/// How long one repository's clone took. It names no repository: only its place in the project, 1 for the primary.
struct Took {
    number: usize,
    total: usize,
    /// From the first clone's start until this one's.
    since: Duration,
    /// How long Gateway took to give the token.
    token: Option<Duration>,
    clone: Duration,
    done: bool,
}

impl std::fmt::Display for Took {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "clone {} of {}: began at {} ms",
            self.number,
            self.total,
            self.since.as_millis()
        )?;
        if let Some(token) = self.token {
            write!(f, ", token {} ms", token.as_millis())?;
        }
        let end = if self.done { "" } else { ", not done" };
        write!(f, ", clone {} ms{end}", self.clone.as_millis())
    }
}

/// The clones that run now, each with git's last progress, so that the progress tells the truth: git's own progress
/// while one runs, and the repositories' names while several run.
struct Running<'a> {
    publish: &'a (dyn Fn(Progress) + Sync),
    repos: Mutex<Vec<(String, Option<Progress>)>>,
}

impl<'a> Running<'a> {
    fn new(publish: &'a (dyn Fn(Progress) + Sync)) -> Self {
        Running {
            publish,
            repos: Mutex::new(Vec::new()),
        }
    }

    fn start(&self, repo: &str) {
        self.join(repo);
        self.show(&lock(&self.repos));
    }

    /// [`Running::start`], which shows nothing until git does: a project of one repository shows git's own words alone.
    fn join(&self, repo: &str) {
        lock(&self.repos).push((repo.to_string(), None));
    }

    fn stop(&self, repo: &str) {
        let mut repos = lock(&self.repos);
        if let Some(at) = repos.iter().position(|(running, _)| running == repo) {
            repos.remove(at);
        }
        if !repos.is_empty() {
            self.show(&repos);
        }
    }

    fn report(&self, repo: &str, progress: Progress) {
        let mut repos = lock(&self.repos);
        if let Some((_, last)) = repos.iter_mut().find(|(running, _)| running == repo) {
            *last = Some(progress);
            // With several clones, only start and stop change the names we show.
            if repos.len() == 1 {
                self.show(&repos);
            }
        }
    }

    /// One clone: git's last progress for it, or its name before git says anything. Several: their names.
    fn show(&self, repos: &[(String, Option<Progress>)]) {
        let progress = match repos {
            [(_, Some(last))] => last.clone(),
            _ => {
                let names: Vec<&str> = repos.iter().map(|(repo, _)| repo.as_str()).collect();
                Progress::stage(&format!("Cloning {}", names.join(", ")))
            }
        };
        (self.publish)(progress);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[path = "siblings_tests.rs"]
pub(super) mod tests;
#[cfg(all(test, unix))]
#[path = "together_tests.rs"]
mod together_tests;
