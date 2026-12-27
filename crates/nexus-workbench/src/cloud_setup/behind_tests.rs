use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::cloud_setup::Start;
use crate::cloud_setup::tests::{NoToken, dir};

/// A machine whose clone is at `<home>/web`, with its setup behind the session `t1`.
fn behind(home: &Path) -> (Setup, PathBuf, PathBuf) {
    let repo = home.join("web");
    std::fs::create_dir_all(repo.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    let file = home.join("setup.json");
    let setup = Setup::default();
    setup.claim("acme/web", file.clone(), Arc::new(NoToken), home);
    setup.setting_up(&repo);
    setup.ready_early("p1".into());
    assert!(setup.follow("t1"));
    (setup, repo, file)
}

#[test]
fn a_host_that_restarts_says_the_setup_was_cut_off_and_never_runs_it_again() {
    let home = dir("behind-restart");
    let (setup, repo, file) = behind(&home);
    assert!(setup.running() && !setup.getting_ready());
    let saved = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        saved.contains(r#""state": "setup""#),
        "the sign-ins are held back: {saved}"
    );

    let next = Setup::default();
    let start = next.claim("acme/web", file.clone(), Arc::new(NoToken), &home);
    assert_eq!(start, Some(Start::CutOff(repo.clone())));
    assert_eq!(next.ready_project().as_deref(), Some("p1"), "the sessions go on");
    let (end, sessions) = next
        .ended_behind(Some(CUT_OFF.into()), "an earlier run's".into())
        .unwrap_or_else(|| panic!("nobody hears it"));
    assert_eq!(sessions, ["t1"]);
    let told = end.for_agent();
    assert!(
        told.contains("cut off") && told.contains(&clone::setup_command(&repo)),
        "{told}"
    );
    assert!(!told.contains("earlier"), "{told}");
    let row = format!("{:?}", end.for_person("t1"));
    assert!(row.contains("Failed") && row.contains("cut off"), "{row}");
    assert!(next.untold_failure().is_none(), "t1 tells it");

    // Ended: the next host has nothing to run.
    let last = Setup::default();
    assert_eq!(last.claim("acme/web", file, Arc::new(NoToken), &home), None);
    assert!(!last.running());
    let _ = std::fs::remove_dir_all(&home);
}

/// Its sessions hear that it failed at once. The sign-ins wait until its last process is gone.
#[test]
fn a_setup_whose_processes_live_on_holds_the_sign_ins_back() {
    let home = dir("behind-held");
    let (setup, _, file) = behind(&home);
    let state = || {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default()["state"].clone()
    };
    let ended = setup.ended_behind_held(Some("it could not be stopped".into()), String::new(), true);
    assert_eq!(ended.map(|(_, sessions)| sessions), Some(vec!["t1".to_string()]));
    assert_eq!(state(), "setup");
    assert!(setup.take_resume().is_none());
    assert!(!setup.let_go(&|| false));
    assert_eq!(state(), "setup");
    assert!(setup.let_go(&|| true));
    assert_eq!(state(), "ready");
    let _ = std::fs::remove_dir_all(&home);
}

/// A cut-off setup that no session heard of is still told after one more restart.
#[test]
fn a_failure_behind_no_session_waits_for_the_first_one() {
    let home = dir("behind-untold");
    let repo = home.join("web");
    std::fs::create_dir_all(repo.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    let file = home.join("setup.json");
    let host = || {
        let setup = Setup::default();
        let start = setup.claim("acme/web", file.clone(), Arc::new(NoToken), &home);
        (setup, start)
    };
    let (first, _) = host();
    first.setting_up(&repo);
    first.ready_early("p1".into());
    let (second, _) = host();
    assert!(second.ended_behind(Some(CUT_OFF.into()), String::new()).is_some());
    let (third, start) = host();
    assert_eq!(start, None);
    let end = third.untold_failure().unwrap_or_else(|| panic!("it is lost"));
    assert!(end.for_agent().contains("cut off"));
    third.changes_told();
    assert!(host().0.untold_failure().is_none(), "told once");
    let _ = std::fs::remove_dir_all(&home);
}

/// The command does what a run of ours does: the script finds each repository by its folder's name.
#[cfg(unix)]
#[test]
fn the_command_for_a_cut_off_setup_runs_it() {
    let home = dir("behind-command");
    let repo = home.join("it's web");
    std::fs::create_dir_all(repo.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    let script = repo.join(clone::SAVED_SETUP);
    crate::process::write_fake_script(&script, "#!/bin/sh\ncd \"it's web\" && echo x > ran\n");
    let ran = crate::process::command("sh")
        .args(["-c", &clone::setup_command(&repo)])
        .status();
    assert!(ran.is_ok_and(|status| status.success()) && repo.join("ran").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_script_with_the_wait_line_keeps_the_agent_waiting() {
    let setup = Setup::default();
    setup.set_script(Some("npm ci".into()));
    assert!(!setup.early(), "off unless Gateway asks");
    setup.set_early(true);
    assert!(setup.early());
    setup.set_script(Some("#!/bin/sh\n  # nexus: wait\nnpm ci".into()));
    assert!(!setup.early());
    setup.set_script(Some("echo '# nexus: wait'".into()));
    assert!(setup.early(), "only a line of its own counts");
}

#[cfg(unix)]
#[test]
fn the_wait_command_ends_with_the_setup_and_prints_how_it_went() {
    let home = dir("behind-wait");
    std::fs::create_dir_all(home.join(".nexus")).unwrap_or_else(|e| panic!("{e}"));
    // What an earlier run left does not end the wait for this one.
    close_wait(&home, "earlier").unwrap_or_else(|e| panic!("{e}"));
    open_wait(&home).unwrap_or_else(|e| panic!("{e}"));
    let mut waiting = crate::process::command("sh")
        .arg(home.join(WAIT))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(waiting.try_wait().is_ok_and(|ended| ended.is_none()), "it did not wait");
    close_wait(&home, "The setup failed").unwrap_or_else(|e| panic!("{e}"));
    let out = waiting.wait_with_output().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "The setup failed\n");
    let _ = std::fs::remove_dir_all(&home);
}
