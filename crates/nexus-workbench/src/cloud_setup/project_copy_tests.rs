use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use super::super::tests::{bare, dir};
use super::super::{Steps, run_with};
use super::*;
use crate::clone::{self, Progress};

/// A home folder with the remotes `web` and `api` beside it.
pub(in crate::cloud_setup) struct Machine {
    pub(in crate::cloud_setup) root: PathBuf,
    pub(in crate::cloud_setup) home: PathBuf,
    /// Clones since the last copy.
    clones: AtomicUsize,
    /// The repositories whose update GitHub refuses.
    refused: Mutex<Vec<String>>,
}

impl Machine {
    pub(in crate::cloud_setup) fn new(name: &str) -> Self {
        let root = dir(name);
        let home = root.join("home");
        std::fs::create_dir_all(&home).expect("home");
        std::fs::create_dir_all(root.join("remotes")).expect("remotes");
        for repo in ["web", "api"] {
            bare(&root.join("remotes"), repo, None);
        }
        Machine {
            root,
            home,
            clones: AtomicUsize::new(0),
            refused: Mutex::default(),
        }
    }

    /// Makes the copy with real clones of the remotes, the script run as this user.
    pub(in crate::cloud_setup) fn make(&self, order: serde_json::Value) -> Result<Copy, String> {
        let order: Order = serde_json::from_value(order).expect("an order");
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let run = |setup: &Setup, repo: &str, siblings: &[SiblingAuth], start: Start, auth: GithubAuth| {
            self.run(setup, repo, siblings, start, auth)
        };
        let made = make_with(&order, &self.home, runtime.handle(), &run);
        self.clones.store(0, Ordering::SeqCst);
        made
    }

    /// One run of a machine's setup.
    fn run(
        &self,
        setup: &Setup,
        repo: &str,
        siblings: &[SiblingAuth],
        start: Start,
        auth: GithubAuth,
    ) -> Result<PathBuf, String> {
        let path = std::env::var("PATH").unwrap_or_default();
        let fetch = |plan: &clone::Plan, dest: &Path, path: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
            let name = plan.urls[0].rsplit('/').next().unwrap_or_default();
            self.clones.fetch_add(1, Ordering::SeqCst);
            let ok = crate::process::command("git")
                .args(["clone", "--quiet"])
                .arg(self.root.join("remotes").join(name))
                .arg(dest)
                .env("PATH", path)
                .status()
                .is_ok_and(|status| status.success());
            ok.then_some(()).ok_or_else(|| "refused".to_string())
        };
        let agents = |dest: &Path, others: &[PathBuf], _: &str| {
            clone::run_project_setup(dest, others, &self.home, &path, Duration::from_secs(30), &|_| {})
        };
        let copy = |repo: &str, at: &Checkout, dest: &Path, auth: &GithubAuth| {
            if self
                .refused
                .lock()
                .expect("refused")
                .iter()
                .any(|name| repo.ends_with(name))
            {
                return Err("refused".into());
            }
            // The clone's own `origin` is the remote beside the home folder.
            let source = crate::cloud_setup::source(repo).expect("a source");
            clone::refresh_at(&source, at, dest, &path, auth)
        };
        let steps = Steps {
            copy: &copy,
            warm: &|_, _, _, _| None,
            fetch: &fetch,
            stop: &AtomicBool::new(false),
            agents: &agents,
        };
        let known = |_: &Path| false;
        run_with(
            setup,
            repo,
            siblings,
            start,
            &self.home,
            &path,
            Some(auth),
            &known,
            &steps,
        )
    }

    /// The machine's own start, with the primary at `branch`.
    pub(in crate::cloud_setup) fn start(
        &self,
        repos: &[&str],
        branch: Option<&str>,
        script: &str,
    ) -> (Setup, Result<PathBuf, String>) {
        let token = || GithubAuth::new("ghs_secret123").expect("a token");
        let setup = Setup::default();
        setup.set_checkout(Checkout {
            folder: None,
            branch: branch.map(String::from),
        });
        setup.set_script(Some(script.to_string()));
        setup.set_project_folder(Some("Shop".into()));
        let given = Arc::new(Given("ghs_secret123".into()));
        let state = self.home.join("setup.json");
        let start = setup.claim(repos[0], state, given, &self.home).expect("a start");
        let siblings: Vec<_> = repos[1..]
            .iter()
            .map(|repo| SiblingAuth {
                repo: repo.to_string(),
                checkout: Checkout::default(),
                auth: Box::new(move || Ok(token())),
            })
            .collect();
        let ran = self.run(&setup, repos[0], &siblings, start, token());
        (setup, ran)
    }

    /// How many repositories were cloned since the copy.
    pub(in crate::cloud_setup) fn cloned(&self) -> usize {
        self.clones.load(Ordering::SeqCst)
    }

    /// GitHub refuses the next updates of `repo`, and still lets it be cloned.
    pub(in crate::cloud_setup) fn refuse(&self, repo: &str) {
        self.refused.lock().expect("refused").push(repo.to_string());
    }

    /// Someone pushes `text` at `path` to `repo`'s default branch.
    pub(in crate::cloud_setup) fn push(&self, repo: &str, path: &str, text: &str) {
        self.commit(repo, "main", path, text);
    }

    /// Someone pushes a new branch of `repo` with `text` at `path`.
    pub(in crate::cloud_setup) fn branch(&self, repo: &str, branch: &str, path: &str, text: &str) {
        self.commit(repo, branch, path, text);
    }

    fn commit(&self, repo: &str, branch: &str, path: &str, text: &str) {
        let work = self.root.join("remotes").join(format!("work-{repo}"));
        let git = |args: &[&str]| {
            let ok = crate::process::command("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(&work)
                .status()
                .is_ok_and(|status| status.success());
            assert!(ok, "git {args:?}");
        };
        git(&["checkout", "--quiet", "-B", branch, "main"]);
        let file = work.join(path);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
        std::fs::write(file, text).expect("write");
        git(&["add", "-A"]);
        git(&["commit", "--quiet", "-m", "more"]);
        let remote = self.root.join("remotes").join(format!("{repo}.git"));
        git(&["push", "--quiet", &remote.to_string_lossy(), branch]);
    }

    fn marker(&self) -> PathBuf {
        self.home.join(MARKER)
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(in crate::cloud_setup) fn order(repos: &[&str], script: &str) -> serde_json::Value {
    let repositories: Vec<_> = repos
        .iter()
        .map(|repo| serde_json::json!({ "repo": repo, "token": "ghs_secret123" }))
        .collect();
    serde_json::json!({ "repositories": repositories, "folder": "Shop", "script": script })
}

#[test]
fn a_copy_holds_every_repository_and_tells_what_the_setup_made() {
    let machine = Machine::new("copy-whole");
    let script = "echo node_modules > web/.gitignore\nmkdir -p web/node_modules/a api/gen\n\
                  echo x > web/node_modules/a/b\necho y > api/gen/c";
    let copy = machine.make(order(&["acme/web", "acme/api"], script)).expect("a copy");
    let shop = machine.home.join("Shop");
    assert!(shop.join("web/node_modules/a/b").is_file() && shop.join("api/gen/c").is_file());
    let made: Vec<_> = copy
        .repositories
        .iter()
        .map(|repo| (&repo.folder[..], &repo.made[..]))
        .collect();
    assert_eq!(
        made,
        [
            ("web", &[".gitignore".to_string(), "node_modules/".into()][..]),
            ("api", &["gen/".to_string()][..])
        ]
    );
    let head = crate::git::head_commit(&shop.join("web")).expect("a commit");
    assert_eq!(copy.repositories[0].commit, head);
    // The marker says the same, and holds no token. Nothing of the making stays.
    let text = std::fs::read_to_string(machine.marker()).expect("marker");
    assert_eq!(serde_json::from_str::<Copy>(&text).expect("a copy"), copy);
    assert!(!text.contains("ghs_secret123"));
    assert!(!machine.home.join(STATE).exists());
    assert!(!shop.join("web").join(clone::SAVED_SETUP).exists());
    // A disk is copied once.
    let again = machine.make(order(&["acme/web"], "true")).expect_err("a second one");
    assert!(again.contains("already"), "{again}");
}

#[test]
fn a_repository_that_cannot_be_had_or_a_setup_that_fails_makes_no_copy() {
    for (name, repos, script, why) in [
        ("copy-primary", &["acme/gone", "acme/web"][..], "true", "refused"),
        (
            "copy-sibling",
            &["acme/web", "acme/gone"][..],
            "true",
            "acme/gone could not be cloned",
        ),
        ("copy-script", &["acme/web"][..], "exit 3", "setup script failed"),
    ] {
        let machine = Machine::new(name);
        let said = machine.make(order(repos, script)).expect_err(name);
        assert!(said.contains(why), "{name}: {said}");
        assert!(!machine.marker().exists(), "{name}");
    }
}

#[test]
fn an_order_that_names_no_plain_project_makes_nothing() {
    let machine = Machine::new("copy-bad");
    let mut folder = order(&["acme/web"], "true");
    folder["folder"] = "../out".into();
    assert!(machine.make(folder).expect_err("folder").contains("plain folder"));
    assert!(machine.make(order(&[], "true")).is_err());
    let mut token = order(&["acme/web"], "true");
    token["repositories"][0]["token"] = "a b".into();
    let said = machine.make(token).expect_err("token");
    assert!(said.contains("shape") && !said.contains("a b"), "{said}");
    assert!(!machine.root.join("out").exists() && !machine.marker().exists());
}
