//! `nexus policy status` and `nexus policy log` as an administrator runs them: the real command, on a computer with no
//! sign-in.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// An empty home with `managed` as the policy file that `NEXUS_MANAGED_CONFIG` names.
fn home(name: &str, managed: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("nexus-policy-limits-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&home).expect("home");
    std::fs::write(home.join("managed.json"), managed).expect("policy");
    home
}

fn policy(home: &Path, words: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nexus"));
    command.env_clear();
    // Windows needs its own variables to start a process at all.
    command.envs(std::env::vars_os().filter(|(name, _)| name == "SystemRoot" || name == "PATH"));
    for name in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
    ] {
        command.env(name, home);
    }
    command.env("NEXUS_CONFIG", home.join("config.json"));
    command.env("NEXUS_MANAGED_CONFIG", home.join("managed.json"));
    command.arg("policy").args(words).current_dir(home);
    command.output().expect("run nexus policy")
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

#[test]
fn status_gives_the_limits_without_a_sign_in() {
    let home = home(
        "status",
        r#"{ "maxPermissionMode": "plan", "allowedAgents": ["claude"] }"#,
    );
    let output = policy(&home, &["status", "--json"]);
    assert!(output.status.success(), "{}", said(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(report["maxPermissionMode"], "plan");
    let place = home.join("managed.json").display().to_string();
    let sources = report["sources"].as_array().expect("the sources");
    assert!(sources.iter().any(|source| source["place"] == place), "{report}");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn status_fails_on_a_policy_it_cannot_read() {
    let home = home("broken", "{ not json");
    let output = policy(&home, &["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(said(&output).contains("not valid JSON"), "{}", said(&output));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn log_runs_without_a_sign_in_and_finds_nothing_on_a_new_computer() {
    let home = home("log", "{}");
    let output = policy(&home, &["log"]);
    assert!(output.status.success(), "{}", said(&output));
    assert!(said(&output).contains("No agent actions"), "{}", said(&output));
    let output = policy(&home, &["log", "--since", "soon"]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let _ = std::fs::remove_dir_all(home);
}
