use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;

use super::*;
use crate::cloud_setup::{Checkout, Start, TokenError, TokenSource};

struct NoToken;

impl TokenSource for NoToken {
    fn token(&self) -> BoxFuture<'static, Result<String, TokenError>> {
        Box::pin(async { Err(TokenError::Failed("none".into())) })
    }
}

fn home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wb-cloud-siblings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// A setup that clones now, so that its progress shows.
fn cloning(home: &Path) -> Setup {
    let setup = Setup::default();
    let start = setup.claim("acme/web", home.join(".nexus/setup.json"), Arc::new(NoToken), home);
    assert_eq!(start, Some(Start::Clone));
    setup
}

fn sibling(repo: &str, auth: Result<GithubAuth, String>) -> SiblingAuth {
    SiblingAuth {
        repo: repo.into(),
        checkout: Checkout::default(),
        auth,
    }
}

fn auth() -> GithubAuth {
    GithubAuth::new("ghs_secret123").unwrap_or_else(|| panic!("plain"))
}

/// Counts the clones that run at the same time. Each waits (up to a limit) until `wanted` run, so clones one after
/// another never reach it.
struct Overlap {
    now: AtomicUsize,
    most: AtomicUsize,
    wanted: usize,
}

impl Overlap {
    fn new(wanted: usize) -> Self {
        Overlap {
            now: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            wanted,
        }
    }

    fn run(&self, dest: &Path) {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(5);
        while self.most.load(Ordering::SeqCst) < self.wanted && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::create_dir_all(dest.join(".git")).unwrap_or_else(|e| panic!("{e}"));
        self.now.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Two siblings clone at the same time, and one that fails is still left out, with why, while the others clone.
#[test]
fn siblings_clone_at_the_same_time_and_a_failed_one_is_left_out() {
    let home = home("together");
    let setup = cloning(&home);
    let overlap = Overlap::new(2);
    let stages = Mutex::new(Vec::new());
    let fetch = |plan: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, progress: &dyn Fn(Progress)| {
        if plan.name == "gone" {
            return Err("could not clone gone".to_string());
        }
        progress(Progress::stage("Receiving objects"));
        overlap.run(dest);
        lock(&stages).extend(setup.stage().map(|progress| progress.stage));
        Ok(())
    };
    let siblings = [
        sibling("acme/api", Ok(auth())),
        sibling("acme/gone", Ok(auth())),
        sibling("acme/docs", Ok(auth())),
        sibling("acme/secret", Err("No access: refused".into())),
    ];
    clone_siblings(&setup, &siblings, &home, "", &fetch);

    assert!(
        overlap.most.load(Ordering::SeqCst) >= 2,
        "two clones ran at the same time"
    );
    assert!(home.join("api/.git").is_dir() && home.join("docs/.git").is_dir());
    let left: Vec<_> = setup.left_out().into_iter().map(|out| (out.repo, out.reason)).collect();
    assert_eq!(
        left,
        [
            ("acme/gone".to_string(), "could not clone gone".to_string()),
            ("acme/secret".to_string(), "No access: refused".to_string()),
        ]
    );
    assert_eq!(
        setup.sibling_folders(),
        [home.join("api"), home.join("docs")],
        "each folder was saved, and only the clones that are there count"
    );
    let stages = lock(&stages).clone();
    assert!(
        stages
            .iter()
            .any(|stage| stage.starts_with("Cloning acme/") && stage.contains(", ")),
        "the progress names the clones that run together: {stages:?}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// No more than [`AT_ONCE`] clones run at the same time.
#[test]
fn no_more_than_four_clone_at_the_same_time() {
    let home = home("bound");
    let setup = cloning(&home);
    let overlap = Overlap::new(AT_ONCE);
    let fetch = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        overlap.run(dest);
        Ok(())
    };
    let siblings: Vec<_> = (0..AT_ONCE + 2)
        .map(|n| sibling(&format!("acme/r{n}"), Ok(auth())))
        .collect();
    let started = Instant::now();
    clone_siblings(&setup, &siblings, &home, "", &fetch);

    assert_eq!(overlap.most.load(Ordering::SeqCst), AT_ONCE);
    assert!(setup.left_out().is_empty());
    assert_eq!(setup.sibling_folders().len(), AT_ONCE + 2);
    assert!(started.elapsed() < Duration::from_secs(30));
    let _ = std::fs::remove_dir_all(&home);
}

/// One clone alone shows git's own progress, as before.
#[test]
fn one_clone_alone_shows_gits_progress() {
    let home = home("alone");
    let setup = cloning(&home);
    let seen = Mutex::new(None);
    let fetch = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, progress: &dyn Fn(Progress)| {
        *lock(&seen) = setup.stage();
        progress(Progress {
            stage: "Receiving objects".into(),
            percent: Some(40),
        });
        assert_eq!(
            setup.stage(),
            Some(Progress {
                stage: "Receiving objects".into(),
                percent: Some(40)
            })
        );
        std::fs::create_dir_all(dest.join(".git")).map_err(|e| e.to_string())
    };
    clone_siblings(&setup, &[sibling("acme/api", Ok(auth()))], &home, "", &fetch);
    assert_eq!(lock(&seen).clone(), Some(Progress::stage("Cloning acme/api")));
    let _ = std::fs::remove_dir_all(&home);
}

/// Two siblings with one folder never share a clone: the second is left out.
#[test]
fn two_siblings_with_one_folder_never_share_it() {
    let home = home("same");
    let setup = cloning(&home);
    let fetch = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        std::fs::create_dir_all(dest.join(".git")).map_err(|e| e.to_string())
    };
    let siblings = [sibling("acme/api", Ok(auth())), sibling("other/api", Ok(auth()))];
    clone_siblings(&setup, &siblings, &home, "", &fetch);
    let left: Vec<_> = setup.left_out().into_iter().map(|out| out.repo).collect();
    assert_eq!(left, ["other/api"]);
    assert_eq!(setup.sibling_folders(), [home.join("api")]);
    let _ = std::fs::remove_dir_all(&home);
}
