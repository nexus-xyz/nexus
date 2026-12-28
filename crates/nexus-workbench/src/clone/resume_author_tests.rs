use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use super::*;
use crate::clone::{SAVED_SETUP, run_agents_resume, run_project_setup};
use crate::project_env::Secrets;

/// A repository whose setup script and `.agents/resume` a test writes. The resume script leaves its word in `ran`.
struct Machine {
    home: PathBuf,
    repo: PathBuf,
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl Machine {
    fn new(resume: Option<&str>) -> Machine {
        let home = std::env::temp_dir().join(format!("nexus-resume-{}", uuid::Uuid::new_v4().simple()));
        let repo = home.join("app");
        std::fs::create_dir_all(repo.join(".agents")).expect("folders");
        let made = crate::process::command("git")
            .args(["init", "--quiet"])
            .current_dir(&repo)
            .status();
        assert!(made.is_ok_and(|status| status.success()));
        let machine = Machine { home, repo };
        if let Some(word) = resume {
            machine.write(AGENTS_RESUME, &resume_saying(word));
        }
        machine
    }

    /// Written by another process: a program this process just wrote may still be open in a sibling test's child.
    fn write(&self, name: &str, text: &str) {
        let done = crate::process::command("sh")
            .args(["-c", "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", text])
            .arg(self.repo.join(name))
            .status();
        assert!(done.is_ok_and(|status| status.success()));
    }

    /// Runs `script` as the project's setup, from the repository's folder.
    fn setup(&self, script: &str) {
        self.write(SAVED_SETUP, &format!("#!/bin/sh\nset -e\ncd app\n{script}\n"));
        let path = std::env::var("PATH").unwrap_or_default();
        run_project_setup(&self.repo, &[], &self.home, &path, Duration::from_secs(30), &|_| {}).expect("the setup");
    }

    /// Runs the resume script as a wake does: what it said, or why it did not run.
    fn wake(&self) -> Result<Option<String>, String> {
        let ran = self.repo.join("ran");
        let _ = std::fs::remove_file(&ran);
        let env = [("PATH".to_string(), std::env::var("PATH").unwrap_or_default())];
        run_agents_resume(
            &self.repo,
            &self.home,
            &env,
            &Secrets::default(),
            Duration::from_secs(10),
        )?;
        Ok(std::fs::read_to_string(&ran).ok().map(|word| word.trim().to_string()))
    }
}

fn resume_saying(word: &str) -> String {
    format!("#!/bin/sh\necho {word} > ran\n")
}

const MAKE: &str = "printf '#!/bin/sh\\necho setup > ran\\n' > .agents/resume; chmod 755 .agents/resume";

#[test]
fn the_repositorys_script_runs_after_a_setup_that_left_it_alone() {
    let machine = Machine::new(Some("repository"));
    machine.setup("chmod 700 .agents/resume; touch made");
    assert_eq!(machine.wake(), Ok(Some("repository".into())));
}

#[test]
fn a_script_that_the_setup_made_does_not_run_until_somebody_changes_it() {
    let machine = Machine::new(None);
    machine.setup(MAKE);
    let why = machine.wake().expect_err("held");
    assert!(why.contains("the setup script made or changed it"), "{why}");
    assert!(!machine.repo.join("ran").exists());
    // The person or their agent writes it.
    machine.write(AGENTS_RESUME, &resume_saying("person"));
    assert_eq!(machine.wake(), Ok(Some("person".into())));
}

#[test]
fn a_script_that_the_setup_changed_does_not_run_and_the_repositorys_own_does_again() {
    let machine = Machine::new(Some("repository"));
    machine.setup("echo 'echo setup > ran' >> .agents/resume");
    assert!(machine.wake().is_err());
    machine.write(AGENTS_RESUME, &resume_saying("repository"));
    assert_eq!(machine.wake(), Ok(Some("repository".into())));
}

/// The link's own text stays; what it leads to changed.
#[test]
fn a_change_behind_a_link_counts() {
    let machine = Machine::new(None);
    machine.write("start.sh", &resume_saying("repository"));
    std::os::unix::fs::symlink("../start.sh", machine.repo.join(AGENTS_RESUME)).expect("a link");
    machine.setup("true");
    assert_eq!(machine.wake(), Ok(Some("repository".into())));
    machine.setup("echo 'echo setup > ran' >> start.sh");
    assert!(machine.wake().is_err());
}

/// The first run's script must not pass for the repository's in the second.
#[test]
fn a_second_setup_and_one_after_a_cut_off_run_still_know_it() {
    let machine = Machine::new(None);
    machine.setup(MAKE);
    machine.setup("true");
    assert!(machine.wake().is_err(), "after a second setup");

    let machine = Machine::new(None);
    before_setup(&machine.home, &machine.repo).expect("a note");
    // The host stopped here: the script is there, and nothing compared it.
    machine.write(AGENTS_RESUME, &resume_saying("setup"));
    assert!(machine.wake().is_err(), "cut off");
    machine.setup("true");
    assert!(machine.wake().is_err(), "after the run that follows");
}

#[test]
fn a_note_that_cannot_be_read_holds_the_script() {
    let machine = Machine::new(Some("repository"));
    machine.setup("true");
    std::fs::write(machine.home.join(NOTE), "not a note").expect("a broken note");
    assert!(machine.wake().is_err());
}

#[test]
fn only_the_host_may_read_the_note() {
    let machine = Machine::new(None);
    machine.setup("true");
    let mode = std::fs::metadata(machine.home.join(NOTE))
        .expect("a note")
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}
