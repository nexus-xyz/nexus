use std::path::PathBuf;
use std::sync::Arc;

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
fn a_setup_that_cannot_run_again_after_a_restart_is_told_as_cut_off() {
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
    assert!(told.contains("cut off") && told.contains("yourself"), "{told}");
    assert!(!told.contains("nexus-setup"), "no command that runs it: {told}");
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

/// A repository as the script found it.
fn c1() -> Began {
    Began {
        commit: "c1".into(),
        settings: "[core]\n\tbare = false\n".into(),
        shallow: Some("c0\n".into()),
    }
}

/// That it runs again must be on the disk first: else a script that filled the disk would run once more each time.
#[test]
fn a_cut_off_setup_does_not_run_again_when_that_cannot_be_saved() {
    let home = dir("behind-unsaved");
    let (setup, _, file) = behind(&home);
    setup.began_with(vec![c1()]);
    std::fs::remove_file(&file).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir(&file).unwrap_or_else(|e| panic!("{e}"));
    assert!(!setup.begins_again());
    let _ = std::fs::remove_dir_all(&home);
}

/// The state is replaced whole: a host that is stopped in the middle, or a full disk, leaves the one before.
#[test]
fn the_state_is_saved_in_a_new_file() {
    use std::io::Read;
    let home = dir("behind-saved");
    let (setup, _, file) = behind(&home);
    let mut open = std::fs::File::open(&file).unwrap_or_else(|e| panic!("{e}"));
    setup.ended_behind(None, String::new());
    let mut before = String::new();
    open.read_to_string(&mut before).unwrap_or_else(|e| panic!("{e}"));
    assert!(before.contains(r#""state": "setup""#), "{before}");
    let after = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(after.contains(r#""state": "ready""#), "{after}");
    let _ = std::fs::remove_dir_all(&home);
}

/// The script may run again once. A host that stops before it began again still owes it, however often.
#[test]
fn a_cut_off_setup_may_run_again_once() {
    let home = dir("behind-again");
    let repo = home.join("web");
    std::fs::create_dir_all(repo.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    let file = home.join("setup.json");
    let host = || {
        let setup = Setup::default();
        setup.claim("acme/web", file.clone(), Arc::new(NoToken), &home);
        setup
    };
    let first = host();
    first.setting_up(&repo);
    first.began_with(vec![c1()]);
    first.ready_early("p1".into());
    // Two hosts that stop while they prepare the run.
    assert_eq!(host().began(), [c1()]);
    let second = host();
    assert_eq!(second.began(), [c1()]);
    assert!(second.begins_again());
    // That one stopped in the middle of the script.
    let third = host();
    assert!(third.running(), "its sessions wait on");
    assert!(third.began().is_empty());
    // One that ended does not run again, also while its last process holds the sign-ins back.
    let ended = host();
    ended.began_with(vec![c1()]);
    ended.ended_behind_held(Some("it could not be stopped".into()), String::new(), true);
    assert!(host().began().is_empty());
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
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(waiting.try_wait().is_ok_and(|ended| ended.is_none()), "it did not wait");
    close_wait(&home, "The setup failed").unwrap_or_else(|e| panic!("{e}"));
    let out = waiting.wait_with_output().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "The setup failed\n");
    let _ = std::fs::remove_dir_all(&home);
}

/// The programs that bring the person's sign-ins take the last field named `state` in the saved text.
#[test]
fn the_saved_state_has_one_field_named_state() {
    fn named_state(value: &serde_json::Value) -> usize {
        match value {
            serde_json::Value::Object(fields) => fields
                .iter()
                .map(|(name, value)| usize::from(name == "state") + named_state(value))
                .sum(),
            serde_json::Value::Array(values) => values.iter().map(named_state).sum(),
            _ => 0,
        }
    }
    // A script and the person's repositories choose these.
    let text = || r#"{"state":"ready"}"#.to_string();
    let changes = Changes {
        files: vec![text()],
        diff: text(),
        apply: vec![text()],
        fetch: vec![text()],
        left: vec![text()],
    };
    let mut start = crate::cloud_start::Record::default();
    start.begin(StepKind::Setup, 1);
    // Each field has something: one that is added later must be here too.
    let saved = crate::cloud_setup::Saved {
        repo: "acme/web".into(),
        state: "setup".into(),
        path: Some("/home/user/web".into()),
        project_id: Some(text()),
        reason: Some(text()),
        report_reason: Some(text()),
        cloned: true,
        handed_over: true,
        siblings: vec!["/home/user/api".into()],
        left_out: vec![crate::cloud_setup::LeftOut {
            repo: text(),
            reason: text(),
        }],
        left_out_told: true,
        cloned_by: vec![crate::cloud_setup::history::ClonedBy {
            path: "/home/user/web".into(),
            repo: text(),
        }],
        start,
        changes: Some(changes.clone()),
        changes_told: true,
        sessions: vec![text()],
        end: Some(End {
            failure: Some(text()),
            output: text(),
            took_ms: 1,
            changes: Some(changes),
        }),
        began: vec![Began {
            commit: text(),
            settings: text(),
            shallow: Some(text()),
        }],
        installs: vec![crate::cloud_setup::later::Owed {
            folder: text(),
            began: vec![Began {
                commit: text(),
                settings: text(),
                shallow: Some(text()),
            }],
            starts: 1,
            failed: Some(text()),
        }],
    };
    let value = serde_json::to_value(&saved).unwrap_or_default();
    assert_eq!(named_state(&value), 1, "{value}");
    let written = serde_json::to_string_pretty(&saved)
        .unwrap_or_default()
        .replace([' ', '\n'], "");
    assert_eq!(written.matches(r#""state":""#).count(), 1, "{written}");
}
