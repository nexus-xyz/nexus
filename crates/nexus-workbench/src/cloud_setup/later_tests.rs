//! A project's other repositories fetched when the task needs them, with real git against local repositories.

use std::os::unix::fs::PermissionsExt as _;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::clone::{GithubAuth, Progress};
use crate::cloud_setup::tests::{NoToken, dir};
use crate::cloud_setup::{Checkout, Sibling, SiblingAuth, Start, Steps, run_with};

fn git(folder: &Path, args: &[&str]) {
    let done = crate::process::command("git")
        .arg("-C")
        .arg(folder)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        done.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A `git` on its own `PATH` that reads `https://github.com/` from `github`, a folder of local repositories.
fn path_to(github: &Path) -> String {
    let bin = github.join("bin");
    std::fs::create_dir_all(&bin).unwrap_or_else(|e| panic!("{e}"));
    let found = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("git"))
                .find(|git| git.is_file())
        })
        .unwrap_or_else(|| panic!("no git"));
    let script = format!(
        "#!/bin/sh\nexec '{}' -c 'url.file://{}/.insteadOf=https://github.com/' \"$@\"\n",
        found.display(),
        github.display()
    );
    let wrapper = bin.join("git");
    // Written by another process, so no handle of this one is open when it runs.
    let written = crate::process::command("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh", &script])
        .arg(&wrapper)
        .status()
        .is_ok_and(|status| status.success());
    assert!(written);
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
    format!("{}:/usr/bin:/bin", bin.display())
}

/// `acme/<name>` in `github`, with `files` on its branch `branch`.
fn repository(github: &Path, name: &str, branch: &str, files: &[(&str, &str)]) {
    let work = github.join("work").join(name);
    std::fs::create_dir_all(&work).unwrap_or_else(|e| panic!("{e}"));
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&work, &["checkout", "-q", "-B", branch]);
    for (file, text) in files {
        std::fs::write(work.join(file), text).unwrap_or_else(|e| panic!("{e}"));
        git(&work, &["add", file]);
    }
    git(&work, &["commit", "-q", "--allow-empty", "-m", "files"]);
    let bare = github.join("acme").join(format!("{name}.git"));
    let done = crate::process::command("git")
        .args(["clone", "-q", "--bare"])
        .arg(&work)
        .arg(&bare)
        .status()
        .is_ok_and(|status| status.success());
    assert!(done);
}

fn sibling(name: &str, branch: Option<&str>) -> Sibling {
    Sibling {
        repo: format!("acme/{name}"),
        token: Arc::new(NoToken),
        checkout: Checkout {
            folder: Some(name.into()),
            branch: branch.map(str::to_string),
        },
    }
}

/// A machine of the project `web` + `siblings` that fetches later, whose boot ran: the folders it cloned.
fn booted(home: &Path, siblings: Vec<Sibling>) -> (Setup, Vec<String>) {
    let setup = Setup::default();
    setup.set_project_folder(Some("Acme".into()));
    setup.set_checkout(Checkout {
        folder: Some("web".into()),
        branch: None,
    });
    let asked: Vec<SiblingAuth> = siblings
        .iter()
        .map(|each| SiblingAuth {
            repo: each.repo.clone(),
            checkout: each.checkout.clone(),
            auth: Box::new(|| Err("the boot asks for no token of a repository it leaves".into())),
        })
        .collect();
    setup.set_siblings(siblings);
    setup.set_fetch_later(true);
    let start = setup
        .claim("acme/web", home.join(".nexus/setup.json"), Arc::new(NoToken), home)
        .unwrap_or_else(|| panic!("nothing to run"));
    assert_eq!(start, Start::Clone);
    let cloned = Mutex::new(Vec::new());
    let fetch = |plan: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        cloned.lock().unwrap_or_else(|e| e.into_inner()).push(plan.name.clone());
        std::fs::create_dir_all(dest.join(".git")).map_err(|e| e.to_string())
    };
    let stop = AtomicBool::new(false);
    let steps = Steps {
        copy: &super::super::tests::no_copy,
        warm: &|_, _, _, _| None,
        fetch: &fetch,
        stop: &stop,
        agents: &|_, _, _| Ok(()),
    };
    run_with(
        &setup,
        "acme/web",
        &asked,
        start,
        home,
        "",
        GithubAuth::new("ghs_planted0123456789"),
        &|_| false,
        &steps,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    setup.ready("prj".into());
    let cloned = cloned.into_inner().unwrap_or_else(|e| e.into_inner());
    (setup, cloned)
}

fn counting() -> (Installer, Arc<Mutex<Vec<PathBuf>>>) {
    let ran = Arc::new(Mutex::new(Vec::new()));
    let seen = ran.clone();
    let installer: Installer = Arc::new(move |arrived: &Arrived<'_>| {
        std::thread::sleep(Duration::from_millis(200));
        seen.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(arrived.dest.to_path_buf());
        Install::Done(None)
    });
    (installer, ran)
}

#[tokio::test]
async fn only_the_first_repository_is_cloned_at_boot_and_another_arrives_when_asked() {
    let home = dir("later-fetch");
    let github = dir("later-fetch-github");
    repository(
        &github,
        "api",
        "dev",
        &[("AGENTS.md", "Run `make check`.\n"), ("code.txt", "api\n")],
    );
    let (setup, cloned) = booted(&home, vec![sibling("api", Some("dev")), sibling("docs", None)]);
    assert_eq!(cloned, ["web"]);
    assert!(setup.left_out().is_empty());
    let shown = setup.view(|_| None).repos;
    assert!(shown.is_empty(), "no project here, so no repositories: {shown:?}");

    let later = Later::new(setup.clone(), home.clone(), path_to(&github));
    let here = |later: &Later| {
        later
            .list()
            .into_iter()
            .map(|each| (each.folder, each.here))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        here(&later),
        [("web".into(), true), ("api".into(), false), ("docs".into(), false)]
    );

    let (installer, installed) = counting();
    let got = later
        .get_with("Acme/API", installer.clone())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let dest = home.join("Acme/api");
    assert_eq!(got.path, dest);
    assert_eq!(
        std::fs::read_to_string(dest.join("code.txt")).ok().as_deref(),
        Some("api\n")
    );
    assert_eq!(got.instructions, [("AGENTS.md", "Run `make check`.\n".to_string())]);
    assert_eq!(got.install, Some(Install::Running));
    assert!(setup.installing(), "the machine stays awake for it");
    let told = got.for_agent();
    assert!(
        told.contains("base branch `dev`") && told.contains("Run `make check`."),
        "{told}"
    );

    // Asked again, it is not cloned again, and the call waits for the install.
    std::fs::write(dest.join("mine.txt"), "work").unwrap_or_else(|e| panic!("{e}"));
    let again = later.get_with("api", installer).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again.install, Some(Install::Done(None)));
    let ran = installed.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(ran, std::slice::from_ref(&dest));
    assert!(dest.join("mine.txt").is_file() && !setup.installing());
    assert_eq!(
        here(&later),
        [("web".into(), true), ("api".into(), true), ("docs".into(), false)]
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&github);
}

/// A host that starts on what the last one saved in `file`.
fn next_host(home: &Path, file: &Path) -> (Setup, Later) {
    let setup = Setup::default();
    setup.set_project_folder(Some("Acme".into()));
    setup.set_checkout(Checkout {
        folder: Some("web".into()),
        branch: None,
    });
    setup.set_siblings(vec![sibling("api", None)]);
    setup.set_fetch_later(true);
    let start = setup.claim("acme/web", file.to_path_buf(), Arc::new(NoToken), home);
    assert_eq!(start, None, "the setup itself is over");
    let later = Later::new(setup.clone(), home.to_path_buf(), "/usr/bin:/bin".into());
    (setup, later)
}

/// Whether the script of each run began, and with which commit.
type Runs = Arc<Mutex<Vec<(bool, String)>>>;

/// An installer that keeps what the host had saved right before its script began (`before`) and right after (`after`):
/// what a host finds that starts when this one stopped there.
fn stopping(file: &Path) -> (Installer, Runs) {
    let runs = Runs::default();
    let (seen, file) = (runs.clone(), file.to_path_buf());
    let installer: Installer = Arc::new(move |arrived: &Arrived<'_>| {
        let keep = |at: &str| std::fs::copy(&file, file.with_file_name(at)).unwrap_or_else(|e| panic!("{e}"));
        keep("before.json");
        let begins = (arrived.begins)();
        keep("after.json");
        let commit = arrived.began.iter().map(|began| began.commit.as_str()).collect();
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.push((begins, commit));
        Install::Done(None)
    });
    (installer, runs)
}

/// A host that stops while a repository's install is owed: the next one runs it again, as the repository arrived, and
/// whoever asks for the repository waits. Only a script that began counts, and none begins a third time.
#[tokio::test]
async fn an_install_that_a_restart_cut_off_runs_once_more() {
    let home = dir("later-cut");
    let github = dir("later-cut-github");
    repository(&github, "api", "main", &[("code.txt", "api\n")]);
    let (setup, _) = booted(&home, vec![sibling("api", None)]);
    let later = Later::new(setup.clone(), home.clone(), path_to(&github));
    let file = home.join(".nexus/setup.json");
    let kept = |at: &str| {
        let to = home.join(".nexus").join(format!("next-{at}"));
        std::fs::copy(home.join(".nexus").join(at), &to).unwrap_or_else(|e| panic!("{e}"));
        to
    };
    let dest = home.join("Acme/api");

    let (installer, runs) = stopping(&file);
    later
        .get_with("api", installer.clone())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let got = later.get_with("api", installer).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got.install, Some(Install::Done(None)));
    let first = runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let [(true, arrived)] = first.as_slice() else {
        panic!("one run that began: {first:?}");
    };
    assert!(!arrived.is_empty());
    // It ended well, so a host that starts now owes nothing.
    assert!(next_host(&home, &file).1.cut_off().is_empty());

    // The agent goes on in the repository meanwhile.
    git(&dest, &["commit", "-q", "--allow-empty", "-m", "the agent's"]);

    // Stopped before the script began: that run does not count.
    let before = kept("before.json");
    let (setup, later) = next_host(&home, &before);
    assert!(setup.installing(), "the machine stays awake, and whoever asks waits");
    assert_eq!(later.cut_off(), [("api".to_string(), dest.clone())]);
    let (installer, runs) = stopping(&before);
    assert_eq!(
        later
            .install_again_with("api", dest.clone(), installer, |_, _| true)
            .await,
        None
    );
    let ran = runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(ran, [(true, arrived.clone())], "as it arrived");
    assert_eq!(setup.install_of("api"), Some(Install::Done(None)));
    assert!(!setup.installing());

    // Stopped after it began, for the first time: it begins once more.
    let after = kept("after.json");
    let (_, later) = next_host(&home, &after);
    let (installer, runs) = stopping(&after);
    assert_eq!(
        later
            .install_again_with("api", dest.clone(), installer, |_, _| true)
            .await,
        None
    );
    let ran = runs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(ran, [(true, arrived.clone())]);

    // And stopped again: it does not begin a third time, and whoever asks hears why, also after one more restart.
    let twice = kept("after.json");
    let (_, later) = next_host(&home, &twice);
    assert_eq!(later.cut_off(), [("api".to_string(), dest.clone())]);
    let (installer, runs) = stopping(&twice);
    let why = later
        .install_again_with("api", dest.clone(), installer.clone(), |_, _| true)
        .await;
    assert_eq!(why.as_deref(), Some(CUT_OFF));
    let (setup, later) = next_host(&home, &twice);
    assert!(later.cut_off().is_empty() && !setup.installing());
    let got = later.get_with("api", installer).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got.install, Some(Install::Failed(CUT_OFF.into())));
    assert!(got.for_agent().contains("Its dependencies are not installed"));
    assert!(runs.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&github);
}

/// A host that stops while it clones owes no install: the repository is not here, and can be asked for again.
#[tokio::test]
async fn a_repository_that_did_not_arrive_is_owed_no_install() {
    let home = dir("later-cut-clone");
    let (setup, _) = booted(&home, vec![sibling("api", None)]);
    setup.owe_install("api", Vec::new());
    setup.owe_install("../web", Vec::new());
    let (setup, later) = next_host(&home, &home.join(".nexus/setup.json"));
    assert!(setup.installing());
    assert!(later.cut_off().is_empty());
    assert!(!setup.installing(), "nothing holds the machine");
    let saved = std::fs::read_to_string(home.join(".nexus/setup.json")).unwrap_or_default();
    assert!(!saved.contains("installs"), "{saved}");
    let _ = std::fs::remove_dir_all(&home);
}

async fn refusal(later: &Later, name: &str, installer: &Installer) -> String {
    match later.get_with(name, installer.clone()).await {
        Ok(got) => panic!("{name} was fetched: {got:?}"),
        Err(why) => why,
    }
}

#[tokio::test]
async fn a_name_outside_the_project_or_a_failed_clone_leaves_nothing() {
    let home = dir("later-refused");
    let github = dir("later-refused-github");
    let (setup, _) = booted(&home, vec![sibling("gone", None)]);
    let later = Later::new(setup.clone(), home.clone(), path_to(&github));
    let (installer, installed) = counting();
    repository(&github, "other", "main", &[]);
    for name in ["acme/other", "../web", "other"] {
        let refused = refusal(&later, name, &installer).await;
        assert!(refused.contains("not a repository of this project"), "{refused}");
    }
    refusal(&later, "gone", &installer).await;
    assert!(!home.join("Acme/gone").exists() && !home.join(".nexus/getting/gone").exists());
    // It can be asked for again, once it can be had.
    repository(&github, "gone", "main", &[("code.txt", "back\n")]);
    later
        .get_with("gone", installer)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(home.join("Acme/gone/code.txt").is_file());
    assert!(installed.lock().unwrap_or_else(|e| e.into_inner()).len() <= 1);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&github);
}

#[test]
fn only_the_projects_own_repositories_are_read_from_a_message() {
    let listed = |repo: &str, folder: &str, here| Listed {
        repo: repo.into(),
        folder: folder.into(),
        branch: None,
        here,
    };
    let list = [
        listed("acme/app", "app", true),
        listed("acme/web", "web", false),
        listed("acme/api.v2", "api.v2", false),
        listed("acme/docs", "docs", false),
    ];
    let named = |text: &str| super::mentioned(text, &list);
    assert_eq!(named("fix @web and @acme/api.v2."), ["web", "api.v2"]);
    assert_eq!(
        named("see (@Web/src/a.rs) and @\"docs/a b.md\", then @web again"),
        ["web", "docs"]
    );
    // Here already, in an address, a longer name, someone else's repository, or no "@".
    for text in [
        "@app",
        "mail me@web",
        "@website",
        "@other/web",
        "the web repository",
        "@",
    ] {
        assert_eq!(named(text), Vec::<String>::new(), "{text}");
    }
}

#[tokio::test]
async fn a_repository_that_a_message_names_arrives_without_a_call() {
    let home = dir("later-named");
    let github = dir("later-named-github");
    repository(&github, "api", "main", &[("code.txt", "api\n")]);
    let (setup, _) = booted(&home, vec![sibling("api", None), sibling("docs", None)]);
    let later = Later::new(setup, home.clone(), path_to(&github));
    assert_eq!(later.fetch_named("read @api please"), ["api"]);
    for _ in 0..600 {
        if home.join("Acme/api/code.txt").is_file() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(home.join("Acme/api/code.txt").is_file());
    assert!(!home.join("Acme/docs").exists());
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&github);
}

#[test]
fn a_refused_clone_does_not_send_a_cloud_agent_to_sign_in() {
    let said = "fatal: could not read Username for 'https://github.com': terminal prompts disabled";
    let why = crate::clone::failure("https://github.com/acme/web.git", said);
    let told = super::not_fetched("acme/web", &why);
    assert!(told.contains("acme/web") && told.contains("no access"), "{told}");
    assert!(!told.contains("gh auth"), "{told}");
    // Another failure keeps git's words.
    assert!(super::not_fetched("acme/web", "the disk is full").ends_with("the disk is full"));
}

#[test]
fn an_instructions_link_that_leads_out_of_the_repository_is_not_read() {
    let home = dir("later-link");
    let repo = home.join("repo");
    std::fs::create_dir_all(&repo).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(home.join("secret"), "credential").unwrap_or_else(|e| panic!("{e}"));
    std::os::unix::fs::symlink(home.join("secret"), repo.join("AGENTS.md")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(repo.join("CLAUDE.md"), "ok").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(instructions(&repo), [("CLAUDE.md", "ok".to_string())]);
    let _ = std::fs::remove_dir_all(&home);
}
