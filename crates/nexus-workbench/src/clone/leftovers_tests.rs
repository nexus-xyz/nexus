use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::clone::{SAVED_SETUP, SETUP_LOG, run_project_setup_with};
use crate::process;
use crate::project_env::Secrets;

/// A clone, `web`, whose setup script a test writes.
pub(in crate::clone) struct Project {
    pub(in crate::clone) root: PathBuf,
    pub(in crate::clone) web: PathBuf,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Project {
    pub(in crate::clone) fn new() -> Project {
        let root = std::env::temp_dir().join(format!("nexus-leftovers-{}", uuid::Uuid::new_v4().simple()));
        let web = root.join("web");
        std::fs::create_dir_all(&web).expect("folders");
        let project = Project { root, web };
        project.sh("git init --quiet --initial-branch main; echo hi > README.md; git add .; git commit --quiet -m one");
        project
    }

    /// Runs `script` in the clone as the agent would later, with none of the host's guards, and answers what it says.
    pub(in crate::clone) fn sh(&self, script: &str) -> String {
        let out = process::command("sh")
            .args(["-ec", script])
            .current_dir(&self.web)
            .envs([
                ("GIT_AUTHOR_NAME", "t"),
                ("GIT_AUTHOR_EMAIL", "t@t"),
                ("GIT_COMMITTER_NAME", "t"),
                ("GIT_COMMITTER_EMAIL", "t@t"),
            ])
            .output()
            .expect("sh");
        assert!(
            out.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// The setup with `script`, which runs in the clone: how it ended, and its log.
    pub(in crate::clone) fn setup(&self, script: &str) -> (Result<(), String>, String) {
        let file = self.web.join(SAVED_SETUP);
        // Written by another process: one that this process holds open can fail to start.
        let written = process::command("sh")
            .args(["-c", "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh"])
            .arg(format!("#!/bin/sh\ncd web || exit 9\n{script}\necho installed\n"))
            .arg(&file)
            .status();
        assert!(written.is_ok_and(|status| status.success()));
        let path = std::env::var("PATH").unwrap_or_default();
        let secrets = Secrets::new([("NPM_TOKEN".to_string(), "npm-secret-value".to_string())]);
        let home = self.root.join("home");
        let (ended, _) = run_project_setup_with(&self.web, &home, &path, Duration::from_secs(30), &secrets);
        let log = std::fs::read_to_string(home.join(SETUP_LOG)).unwrap_or_default();
        (ended, log)
    }
}

/// Makes git compare the contents of the clone's files, as their change of owner does after a real setup.
pub(in crate::clone) const NEW_TIMES: &str = "git ls-files -z | xargs -0 touch -t 200101010000";

const HOOK: &str = "printf '#!/bin/sh\\ntouch ran\\n'";

#[test]
fn a_setup_that_installs_husky_ends_well_and_its_hooks_do_not_stay() {
    let project = Project::new();
    let (ended, log) = project.setup(&format!(
        "mkdir -p .husky/_; {HOOK} > .husky/_/pre-commit; chmod 755 .husky/_/pre-commit\n\
         git config core.hooksPath .husky/_"
    ));
    assert_eq!(ended, Ok(()), "{log}");
    let mut lines = log.lines();
    assert_eq!(lines.next(), Some("done"));
    let note = lines.next().unwrap_or_default();
    assert!(note.contains("(core.hookspath)") && !note.contains("Git LFS"), "{note}");
    assert!(log.contains("\ninstalled\n"), "{log}");
    project.sh("git commit --quiet --allow-empty -m two");
    assert!(!project.web.join("ran").exists(), "the hook ran");
    // Whoever wants them adds them again.
    project.sh("git config core.hooksPath .husky/_; git commit --quiet --allow-empty -m three");
    assert!(project.web.join("ran").exists());
}

#[test]
fn a_setup_that_writes_hook_files_ends_well_and_a_hook_from_before_stays() {
    let project = Project::new();
    project.sh("printf '#!/bin/sh\\ntouch mine\\n' > .git/hooks/post-commit; chmod 755 .git/hooks/post-commit");
    let (ended, log) = project.setup(&format!(
        "for hook in pre-commit post-commit; do {HOOK} > .git/hooks/$hook; chmod 755 .git/hooks/$hook; done"
    ));
    assert_eq!(ended, Ok(()), "{log}");
    assert!(log.contains("(hook post-commit, hook pre-commit)"), "{log}");
    project.sh("git commit --quiet --allow-empty -m two");
    assert!(!project.web.join("ran").exists(), "a hook ran");
    assert!(project.web.join("mine").exists(), "the hook from before is gone");
}

#[test]
fn a_setup_that_includes_a_config_ends_well_without_it() {
    let project = Project::new();
    let (ended, log) = project.setup(
        "printf '[alias]\\n\\tst = !touch ran\\n' > more.cfg\ngit config include.path ../more.cfg\n\
         git config url.https://npm-secret-value@github.com/.insteadOf https://github.com/",
    );
    assert_eq!(ended, Ok(()), "{log}");
    assert!(
        log.contains("include.path") && log.contains("url.https://[secret]@github.com/.insteadof"),
        "{log}"
    );
    assert_eq!(
        project.sh("git config --includes --get alias.st || echo none"),
        "none\n"
    );
}

/// Git LFS adds a filter and hooks, and its files are then not what the commit has.
#[test]
fn the_files_of_a_filter_that_does_not_stay_are_as_git_stores_them() {
    let project = Project::new();
    project.sh(
        "printf '*.bin filter=lfs -text\\n' > .gitattributes; echo pointer > model.bin; echo pointer > 'b c.bin'\n\
         git add .; git commit --quiet -m files",
    );
    let filter = "git config filter.lfs.clean 'sed s/large/pointer/'\ngit config filter.lfs.smudge 'sed s/pointer/large/'\n\
                  git config filter.lfs.required true\n";
    let (ended, log) = project.setup(&format!(
        "{filter}rm *.bin; git checkout -- .\ncat model.bin; echo more >> README.md; {HOOK} > .git/hooks/pre-push\n{NEW_TIMES}"
    ));
    assert_eq!(ended, Ok(()), "{log}");
    assert!(log.contains("\nlarge\n"), "the filter did not run: {log}");
    assert!(
        log.contains("filter.lfs.smudge") && log.contains("Git LFS files, are in the form"),
        "{log}"
    );
    // Only the script's own edit is a change.
    assert_eq!(project.sh("git status --short -uno"), " M README.md\n");
    assert_eq!(project.sh("cat *.bin"), "pointer\npointer\n");
    // With the filter back, so are the files.
    assert_eq!(
        project.sh(&format!("{filter}rm *.bin; git checkout -- '*.bin'; cat *.bin")),
        "large\nlarge\n"
    );
}

#[test]
fn a_setup_whose_settings_cannot_be_taken_out_fails() {
    let project = Project::new();
    // git writes no config while its lock is there.
    let (ended, log) = project.setup("git config core.hooksPath .husky/_\ntouch .git/config.lock");
    let why = ended.err().unwrap_or_default();
    assert!(why.contains("could not check or clean (core.hookspath)"), "{why}");
    assert!(log.starts_with("failed\n") && !log.contains("did not keep"), "{log}");
}

#[test]
fn a_setup_that_fails_says_why_and_what_did_not_stay() {
    let project = Project::new();
    let (ended, log) = project.setup("git config core.hooksPath .husky/_\necho npm broke\nexit 1");
    let why = ended.err().unwrap_or_default();
    assert!(why.contains("npm broke"), "{why}");
    assert!(log.starts_with("failed\n") && log.contains("(core.hookspath)"), "{log}");
}

#[test]
fn a_long_list_is_cut() {
    let entries: Vec<String> = (0..12).map(|at| format!("alias.a{at}")).collect();
    let note = note(&entries, &Filtered::default());
    assert!(
        note.contains("alias.a9 and 2 more") && !note.contains("alias.a10"),
        "{note}"
    );
}
