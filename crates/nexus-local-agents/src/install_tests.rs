//! Stand-in installers: no test here installs a real agent.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use super::{Failure, run};

fn env(home: &Path) -> HashMap<String, String> {
    HashMap::from([
        ("HOME".into(), home.to_string_lossy().into_owned()),
        ("PATH".into(), "/usr/bin:/bin".into()),
    ])
}

#[tokio::test]
async fn an_installer_is_heard_line_by_line_and_gets_only_its_environment() {
    let home = tempfile::tempdir().expect("a home");
    let lines = Mutex::new(Vec::new());
    let said = |line: &str| lines.lock().expect("lines").push(line.to_owned());
    let command = "printf 'one\\r two\\n\\n'; echo three >&2; echo \"token ${CARGO_MANIFEST_DIR:-none}\"";
    assert_eq!(run(command, &env(home.path()), &said).await, Ok(()));
    let mut lines = lines.into_inner().expect("lines");
    lines.sort();
    assert_eq!(lines, ["one", "three", "token none", "two"]);
}

#[tokio::test]
async fn an_installer_that_wants_a_password_gets_none() {
    let home = tempfile::tempdir().expect("a home");
    // A real `sudo` that needs no password must not run either.
    let tools = home.path().join("tools");
    std::fs::create_dir(&tools).expect("a folder");
    let ran = home.path().join("ran");
    crate::output::write_fake_script(&tools.join("sudo"), &format!("#!/bin/sh\n: > '{}'\n", ran.display()));
    let mut env = env(home.path());
    env.insert("PATH".into(), format!("{}:/usr/bin:/bin", tools.display()));
    for command in ["sudo true", "pkexec true 2>/dev/null || exit 3"] {
        assert_eq!(
            run(command, &env, &|_| {}).await,
            Err(Failure::NeedsPassword),
            "{command}"
        );
    }
    assert!(!ran.exists());
    // One that goes on without it did its work.
    assert_eq!(run("sudo true || true", &env, &|_| {}).await, Ok(()));
}

#[tokio::test]
async fn a_failure_has_the_installers_own_reason() {
    let home = tempfile::tempdir().expect("a home");
    let failed = run("echo 'No space left.' >&2; exit 1", &env(home.path()), &|_| {}).await;
    assert_eq!(failed, Err(Failure::Said("No space left.".into())));
}

#[tokio::test]
async fn an_installer_that_is_dropped_ends_with_what_it_started() {
    let home = tempfile::tempdir().expect("a home");
    let late = home.path().join("late");
    let command = format!("(sleep 1; : > '{}') & echo started; wait", late.display());
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
    let env = env(home.path());
    let said = move |_: &str| {
        let _ = tell.send(());
    };
    tokio::select! {
        ended = run(&command, &env, &said) => panic!("{ended:?}"),
        _ = told.recv() => {}
    }
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(!late.exists(), "its child went on");
}
