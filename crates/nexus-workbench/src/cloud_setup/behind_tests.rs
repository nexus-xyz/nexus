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
fn a_host_that_restarts_runs_the_setup_again_behind_the_same_sessions() {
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
    assert_eq!(start, Some(Start::SetupAt(repo)));
    assert_eq!(next.ready_project().as_deref(), Some("p1"), "the sessions go on");
    let (end, sessions) = next
        .ended_behind(Some("it failed".into()), "output".into())
        .unwrap_or_else(|| panic!("it did not run"));
    assert_eq!(sessions, ["t1"]);
    assert!(end.for_agent().contains("it failed") && end.for_agent().contains("output"));
    assert!(next.untold_failure().is_none(), "t1 tells it");

    // Ended: the next host has nothing to run.
    let last = Setup::default();
    assert_eq!(last.claim("acme/web", file, Arc::new(NoToken), &home), None);
    assert!(!last.running());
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
