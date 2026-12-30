//! The primary and the other repositories clone at the same time: what that may never change.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use super::tests::Overlap;
use super::*;
use crate::clone::GithubAuth;
use crate::cloud_setup::tests::{NoToken, dir};
use crate::cloud_setup::{Checkout, Start, Steps, run_with};

const TOKEN: &str = "ghs_planted0123456789";

fn auth() -> GithubAuth {
    GithubAuth::new(TOKEN).unwrap_or_else(|| panic!("plain"))
}

fn claimed(home: &Path) -> (Setup, Start) {
    let setup = Setup::default();
    let start = setup
        .claim("acme/web", home.join(".nexus/setup.json"), Arc::new(NoToken), home)
        .unwrap_or_else(|| panic!("nothing to run"));
    (setup, start)
}

/// `names` of `acme`, each with a token when asked. `asked` hears each ask.
fn wanted(names: &[&str], asked: impl Fn() + Send + Sync + Clone + 'static) -> Vec<SiblingAuth> {
    names
        .iter()
        .map(|name| {
            let asked = asked.clone();
            SiblingAuth {
                repo: format!("acme/{name}"),
                checkout: Checkout::default(),
                auth: Box::new(move || {
                    asked();
                    Ok(auth())
                }),
            }
        })
        .collect()
}

/// A whole run at `home` with `fetch`, whose setup script does nothing.
fn run(
    setup: &Setup,
    siblings: &[SiblingAuth],
    start: Start,
    home: &Path,
    path: &str,
    fetch: Fetch,
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    let steps = Steps {
        copy: &super::super::tests::no_copy,
        warm: &|_, _, _, _| None,
        fetch,
        stop,
        agents: &|_, _, _| Ok(()),
    };
    run_with(
        setup,
        "acme/web",
        siblings,
        start,
        home,
        path,
        Some(auth()),
        &|_| false,
        &steps,
    )
}

fn made(dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest.join(".git")).map_err(|e| e.to_string())
}

/// The primary's clone runs beside three others, never more than four together, and a token is asked for only when
/// its clone is next: no more than four are out at any moment, however many repositories the project has.
#[test]
fn the_primary_clones_beside_the_others_and_four_tokens_are_the_most() {
    let home = dir("together-four");
    let (setup, start) = claimed(&home);
    let overlap = Overlap::new(AT_ONCE);
    // The primary's token is there before the run.
    let out = Arc::new((AtomicUsize::new(1), AtomicUsize::new(1)));
    let asked = {
        let out = out.clone();
        move || {
            let now = out.0.fetch_add(1, Ordering::SeqCst) + 1;
            out.1.fetch_max(now, Ordering::SeqCst);
        }
    };
    let first = Mutex::new(Vec::new());
    let fetch = |plan: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        lock(&first).push(plan.name.clone());
        overlap.run(dest);
        out.0.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    };
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let siblings = wanted(&names, asked);
    let stop = AtomicBool::new(false);
    let dest = run(&setup, &siblings, start, &home, "", &fetch, &stop).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(dest, home.join("web"));
    assert_eq!(overlap.most(), AT_ONCE);
    assert!(
        lock(&first)[..AT_ONCE].contains(&"web".to_string()),
        "the primary is one of the first: {first:?}"
    );
    assert_eq!(out.1.load(Ordering::SeqCst), AT_ONCE, "the most tokens at one moment");
    assert_eq!(out.0.load(Ordering::SeqCst), 0);
    assert_eq!(setup.sibling_folders().len(), names.len());
    assert!(setup.left_out().is_empty());
    let _ = std::fs::remove_dir_all(&home);
}

/// One repository that fails, by its token or its clone, takes no other with it.
#[test]
fn one_that_fails_does_not_take_the_others_with_it() {
    let home = dir("together-one-fails");
    let (setup, start) = claimed(&home);
    let fetch = |plan: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        if plan.name == "gone" {
            return Err("could not clone gone".to_string());
        }
        made(dest)
    };
    let mut siblings = wanted(&["api", "gone", "docs", "secret"], || {});
    siblings[3].auth = Box::new(|| Err("No access: refused".into()));
    let stop = AtomicBool::new(false);
    run(&setup, &siblings, start, &home, "", &fetch, &stop).unwrap_or_else(|e| panic!("{e}"));
    assert!(!stop.load(Ordering::SeqCst));
    for name in ["web", "api", "docs"] {
        assert!(home.join(name).join(".git").is_dir(), "{name}");
    }
    let left: Vec<_> = setup.left_out().into_iter().map(|out| (out.repo, out.reason)).collect();
    assert_eq!(
        left,
        [
            ("acme/gone".to_string(), "could not clone gone".to_string()),
            ("acme/secret".to_string(), "No access: refused".to_string()),
        ]
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// A sibling that wants the primary's folder never gets it, also while the primary still clones.
#[test]
fn the_primarys_folder_is_never_a_siblings() {
    let home = dir("together-folder");
    let (setup, start) = claimed(&home);
    let owners = Mutex::new(Vec::new());
    let fetch = |plan: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        lock(&owners).extend(plan.urls.clone());
        made(dest)
    };
    let mut siblings = wanted(&["api"], || {});
    siblings.extend(wanted(&["web"], || panic!("no token is asked for it")));
    siblings[1].repo = "other/web".into();
    let stop = AtomicBool::new(false);
    run(&setup, &siblings, start, &home, "", &fetch, &stop).unwrap_or_else(|e| panic!("{e}"));
    let mut owners = lock(&owners).clone();
    owners.sort();
    assert_eq!(
        owners,
        ["https://github.com/acme/api.git", "https://github.com/acme/web.git"]
    );
    let left: Vec<_> = setup.left_out().into_iter().map(|out| out.repo).collect();
    assert_eq!(left, ["other/web"]);
    let _ = std::fs::remove_dir_all(&home);
}

/// The host stops while four clones run: the next host finds every one in the saved state, and none of their half
/// folders stays.
#[test]
fn a_restart_midway_leaves_no_half_folder() {
    let home = dir("together-restart");
    let (setup, start) = claimed(&home);
    let names = ["web", "api", "docs", "site"];
    let siblings = wanted(&names[1..], || {});
    let halves = AtomicUsize::new(0);
    let restarted = AtomicBool::new(false);
    let fetch = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        std::fs::write(home.join("mine"), "").map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dest.join(".git/objects")).map_err(|e| e.to_string())?;
        halves.fetch_add(1, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(60);
        while !restarted.load(Ordering::SeqCst) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("the host stopped".to_string())
    };
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let run = scope.spawn(|| run(&setup, &siblings, start, &home, "", &fetch, &stop));
        let until = Instant::now() + Duration::from_secs(60);
        while halves.load(Ordering::SeqCst) < names.len() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let there = |name: &&str| home.join(name).exists();
        let before = names.iter().filter(|name| there(name)).count();
        // The next host reads what is on the disk at this moment.
        let (_, next) = claimed(&home);
        let after: Vec<_> = names.iter().filter(|name| there(name)).collect();
        restarted.store(true, Ordering::SeqCst);
        assert!(run.join().unwrap_or_else(|_| panic!("the run panicked")).is_err());
        assert_eq!(before, names.len(), "every clone was half done");
        assert!(after.is_empty(), "a half folder stayed: {after:?}");
        assert_eq!(next, Start::Clone);
    });
    assert!(home.join("mine").exists(), "nothing else in the home folder goes");
    let _ = std::fs::remove_dir_all(&home);
}

/// The timer says a number and its times, and no name.
#[test]
fn the_timer_names_no_repository() {
    let mut took = Took {
        number: 2,
        total: 15,
        since: Duration::from_millis(12),
        token: Some(Duration::from_millis(340)),
        clone: Duration::from_millis(5120),
        done: true,
    };
    assert_eq!(
        took.to_string(),
        "clone 2 of 15: began at 12 ms, token 340 ms, clone 5120 ms"
    );
    took.token = None;
    took.done = false;
    assert_eq!(
        took.to_string(),
        "clone 2 of 15: began at 12 ms, clone 5120 ms, not done"
    );
}

/// The real git over a stand-in for GitHub: bare repositories under `root/remotes`. `git` on the answered `PATH` writes
/// its arguments, and whether it was signed in, to `root/home/git.log`, then runs the real one. With `slow` as the
/// repository, it makes half a clone, says so in `root/half` and hangs; the clone of `gone` waits for that first.
fn stand_in(root: &Path, repos: &[&str]) -> String {
    let real = std::env::var("PATH").unwrap_or_default();
    let git = |dir: &Path, args: &[&str]| {
        let ok = crate::process::command("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .status()
            .is_ok_and(|status| status.success());
        assert!(ok, "git {args:?}");
    };
    let remotes = root.join("remotes/acme");
    let work = root.join("work");
    for folder in [&remotes, &work, &root.join("home"), &root.join("bin")] {
        std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{e}"));
    }
    git(&work, &["init", "--quiet"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
    for repo in repos {
        let bare = remotes.join(format!("{repo}.git"));
        git(
            root,
            &[
                "clone",
                "--quiet",
                "--bare",
                &work.to_string_lossy(),
                &bare.to_string_lossy(),
            ],
        );
    }
    let script = r#"#!/bin/sh
PATH="REAL"
export PATH
[ -n "$GIT_CONFIG_VALUE_0" ] && echo "signed in" >> "ROOT/home/git.log"
echo "$@" >> "ROOT/home/git.log"
for last; do :; done
case "$*" in
*acme/slow.git*)
  mkdir -p "$last/.git/objects"
  echo half > "$last/.git/objects/half"
  sleep 300 &
  echo $! > "ROOT/child"
  mv "ROOT/child" "ROOT/half"
  wait
  ;;
*acme/gone.git*)
  while [ ! -e "ROOT/half" ]; do sleep 0.05; done
  ;;
esac
exec git -c "url.file://ROOT/remotes/.insteadOf=https://github.com/" "$@"
"#
    .replace("REAL", &real)
    .replace("ROOT", &root.to_string_lossy());
    crate::process::write_fake_script(&root.join("bin/git"), &script);
    format!("{}:{real}", root.join("bin").display())
}

/// Every file under `at` that holds one of `secrets`.
fn holding(at: &Path, secrets: &[String], found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(at).unwrap_or_else(|e| panic!("{e}")).flatten() {
        let path = entry.path();
        let kind = entry.file_type().unwrap_or_else(|e| panic!("{e}"));
        if kind.is_dir() {
            holding(&path, secrets, found);
        } else if kind.is_file() {
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let holds = |secret: &String| bytes.windows(secret.len()).any(|part| part == secret.as_bytes());
            if secrets.iter().any(holds) {
                found.push(path);
            }
        }
    }
}

/// The token as it is, and as git sends it.
fn secrets() -> Vec<String> {
    use base64::Engine as _;
    let sent = base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{TOKEN}"));
    vec![TOKEN.to_string(), sent]
}

/// Whether this process is the run that [`output_of`] started for `test`.
const INNER: &str = "NEXUS_TEST_CLONES_INNER";

/// Runs the test `name` of this file alone in a process of its own, in `root`, and answers all it printed.
fn output_of(name: &str, root: &Path) -> String {
    let test = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let out = crate::process::command(test)
        .args([&format!("{module}::{name}"), "--exact", "--nocapture"])
        .env(INNER, root)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the inner run ran nothing: {said}");
    said
}

fn no_token_in(said: &str, home: &Path) {
    let secrets = secrets();
    assert!(!secrets.iter().any(|secret| said.contains(secret)), "in the output");
    let mut found = Vec::new();
    holding(home, &secrets, &mut found);
    assert!(found.is_empty(), "on the disk: {found:?}");
    let log = std::fs::read_to_string(home.join("git.log")).unwrap_or_default();
    assert!(log.contains("signed in"), "git had the token: {log}");
    // The search finds what is there.
    std::fs::write(home.join("planted"), format!("x{TOKEN}")).unwrap_or_else(|e| panic!("{e}"));
    holding(home, &secrets, &mut found);
    assert_eq!(found, [home.join("planted")]);
}

/// Real clones with a token: it is in no file of the home folder and in nothing the host prints.
#[test]
fn a_clones_token_is_not_on_the_disk_or_in_the_output() {
    if let Some(root) = std::env::var_os(INNER).map(PathBuf::from) {
        let home = root.join("home");
        let path = stand_in(&root, &["web", "api", "docs"]);
        let (setup, start) = claimed(&home);
        let stop = AtomicBool::new(false);
        let fetch = |plan: &clone::Plan, dest: &Path, path: &str, auth: &GithubAuth, progress: &dyn Fn(Progress)| {
            clone::clone_with(plan, dest, path, auth, &stop, progress)
        };
        let siblings = wanted(&["api", "nowhere", "docs"], || {});
        run(&setup, &siblings, start, &home, &path, &fetch, &stop).unwrap_or_else(|e| panic!("{e}"));
        for name in ["web", "api", "docs"] {
            assert!(home.join(name).join(".git/HEAD").is_file(), "{name}");
        }
        assert_eq!(setup.left_out().len(), 1);
        return;
    }
    let root = dir("together-token");
    let said = output_of("a_clones_token_is_not_on_the_disk_or_in_the_output", &root);
    assert!(said.contains("clone 1 of 4: "), "{said}");
    no_token_in(&said, &root.join("home"));
    let _ = std::fs::remove_dir_all(&root);
}

/// The primary fails while others clone: git is killed with what it started, no folder stays, finished or half, and
/// the token is nowhere. Try again then clones them all.
#[test]
fn a_primary_that_fails_stops_the_others_and_leaves_nothing() {
    if let Some(root) = std::env::var_os(INNER).map(PathBuf::from) {
        let home = root.join("home");
        let path = stand_in(&root, &["api"]);
        let (setup, _) = claimed(&home);
        setup.set_checkout(Checkout::default());
        let stop = AtomicBool::new(false);
        let real = |plan: &clone::Plan, dest: &Path, path: &str, auth: &GithubAuth, progress: &dyn Fn(Progress)| {
            clone::clone_with(plan, dest, path, auth, &stop, progress)
        };
        // The primary is no repository of the stand-in, and fails once `slow` hangs and `api` is there.
        let fetch = |plan: &clone::Plan, dest: &Path, path: &str, auth: &GithubAuth, progress: &dyn Fn(Progress)| {
            if plan.name == "web" {
                let until = Instant::now() + Duration::from_secs(60);
                while !home.join("api/.git/HEAD").is_file() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(5));
                }
                let mut gone = plan.clone();
                gone.urls = vec!["https://github.com/acme/gone.git".into()];
                return real(&gone, dest, path, auth, progress);
            }
            real(plan, dest, path, auth, progress)
        };
        let siblings = wanted(&["slow", "api"], || {});
        let began = Instant::now();
        let failed = run(&setup, &siblings, Start::Clone, &home, &path, &fetch, &stop);
        assert!(failed.is_err());
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "it did not wait for the slow one"
        );
        for name in ["web", "slow", "api"] {
            assert!(!home.join(name).exists(), "{name} stayed");
        }
        assert!(setup.left_out().is_empty() && setup.sibling_folders().is_empty());

        // Try again: every folder is free.
        let again = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| made(dest);
        let stop = AtomicBool::new(false);
        run(&setup, &siblings, Start::Clone, &home, &path, &again, &stop).unwrap_or_else(|e| panic!("{e}"));
        assert!(setup.left_out().is_empty(), "{:?}", setup.left_out());
        assert_eq!(setup.sibling_folders().len(), 2);
        return;
    }
    let root = dir("together-stopped");
    let said = output_of("a_primary_that_fails_stops_the_others_and_leaves_nothing", &root);
    let child = std::fs::read_to_string(root.join("half")).unwrap_or_else(|e| panic!("{e}"));
    let lives = || {
        crate::process::command("kill")
            .args(["-0", child.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    // A killed process stays in the list until its new parent reaps it.
    let until = Instant::now() + Duration::from_secs(10);
    while lives() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!lives(), "what git started still runs");
    no_token_in(&said, &root.join("home"));
    let _ = std::fs::remove_dir_all(&root);
}
