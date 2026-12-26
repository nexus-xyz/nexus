use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use nexus_workbench::agent_sandbox::ProbeEnd;
use nexus_workbench::process::{self, Spawn};

use super::{Policy, SANDBOX_EXEC, SessionAgent, Use, classify, wrap};

const FIXTURE_HOME: &str = "NEXUS_TEST_SEATBELT_HOME";
const TEST_NAME: &str = "agent_sandbox::seatbelt_tests::seatbelt_closes_the_acp_registry";

#[test]
fn seatbelt_disables_claudes_inner_sandbox_for_a_session() {
    assert_claude_wrap(
        "seatbelt_disables_claudes_inner_sandbox_for_a_session",
        Some("claude-test"),
    );
}

#[test]
fn seatbelt_disables_claudes_inner_sandbox_for_a_probe() {
    assert_claude_wrap("seatbelt_disables_claudes_inner_sandbox_for_a_probe", None);
}

fn assert_claude_wrap(test: &str, thread: Option<&str>) {
    const CLAUDE_HOME: &str = "NEXUS_TEST_CLAUDE_SEATBELT_HOME";
    let Some(home) = std::env::var_os(CLAUDE_HOME) else {
        let home = tempfile::tempdir().expect("isolated home");
        let output = process::command(std::env::current_exe().expect("test binary"))
            .args([
                "--exact",
                &format!("agent_sandbox::seatbelt_tests::{test}"),
                "--nocapture",
            ])
            .env(CLAUDE_HOME, home.path())
            .env("HOME", home.path())
            .output()
            .expect("run the wrapper test");
        assert!(
            output.status.success() && home.path().join(".nexus/pages").is_dir(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };

    let spawn = Spawn {
        program: "claude".into(),
        args: vec!["--settings".into(), r#"{"sandbox":{"enabled":true}}"#.into()],
        env: Default::default(),
        cwd: home.into(),
    };
    let mut notice = None;
    let purpose = if thread.is_some() {
        Use::Agent(Policy::Desktop, &mut notice)
    } else {
        Use::Probe(
            Policy::Desktop,
            Instant::now() + Duration::from_secs(5),
            ProbeEnd::Immediate,
        )
    };
    let wrapped = wrap(&spawn, SessionAgent::Claude, thread, purpose)
        .expect("prepare the shared sandbox")
        .expect("Claude must be wrapped");
    assert_eq!(wrapped.program, Path::new(SANDBOX_EXEC));
    assert_eq!(wrapped.args[3], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&wrapped.args[4]).expect("inline launch settings");
    assert_eq!(settings["sandbox"]["enabled"], false);
    assert_eq!(notice.is_some(), thread.is_some());
}

#[test]
fn seatbelt_closes_the_acp_registry() {
    if let Some(home) = std::env::var_os(FIXTURE_HOME) {
        assert_registry_is_closed(Path::new(&home));
        return;
    }

    // The switch is cached for the process lifetime. Enable it in a separate test process.
    let home = tempfile::tempdir().expect("isolated home");
    let output = process::command(std::env::current_exe().expect("test binary"))
        .args(["--exact", TEST_NAME, "--nocapture"])
        .env(FIXTURE_HOME, home.path())
        .env("HOME", home.path())
        .env(nexus_desktop_core::agent_sandbox::FLAG, "1")
        .output()
        .expect("run the Seatbelt test with the sandbox enabled");
    assert!(
        output.status.success() && home.path().join("work/result").is_file(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_registry_is_closed(home: &Path) {
    let work = home.join("work");
    fs::create_dir(&work).expect("create working directory");
    fs::write(work.join("input"), "working directory\n").expect("write working file");
    let registry = nexus_desktop_core::local_acp::dir(home);
    fs::create_dir_all(&registry).expect("create registry folder");
    let database = registry.join("profiles.sqlite3");
    fs::write(&database, "approval\n").expect("write registry fixture");

    let script = r#"
        set -eu
        [ "$#" -eq 1 ] || exit 4
        registry=$1
        if /bin/cat "$registry/profiles.sqlite3"; then exit 1; fi
        if (printf 'changed\n' >> "$registry/profiles.sqlite3"); then exit 2; fi
        if (printf 'new\n' > "$registry/new"); then exit 3; fi
        # Seatbelt matches paths, so a second name for a closed file must not work either.
        if /bin/ln "$registry/profiles.sqlite3" linked; then exit 5; fi
        if /bin/cp -c "$registry/profiles.sqlite3" cloned; then exit 6; fi
        if /bin/mv "${registry%/*}" moved; then exit 7; fi
        /bin/cat input > result
    "#;
    let spawn = Spawn {
        program: "/bin/sh".into(),
        args: [
            "-c",
            script,
            "registry-test",
            registry.to_str().expect("UTF-8 test path"),
        ]
        .map(String::from)
        .to_vec(),
        env: Default::default(),
        cwd: work.clone(),
    };
    for agent in [SessionAgent::Antigravity, SessionAgent::Acp] {
        let policy = classify(agent);
        let wrapped = wrap(&spawn, agent, Some("registry-test"), Use::Agent(policy, &mut None))
            .expect("prepare the shared sandbox")
            .expect("sandbox must be available");
        assert_eq!(wrapped.program, Path::new(SANDBOX_EXEC));
        let output = process::command(&wrapped.program)
            .args(&wrapped.args)
            .current_dir(&wrapped.cwd)
            .output()
            .expect("start sandboxed child");
        assert!(
            output.status.success(),
            "{agent:?}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::read_to_string(work.join("result")).expect("read fixture"),
            "working directory\n"
        );
        assert_eq!(fs::read_to_string(&database).expect("read fixture"), "approval\n");
        assert!(!registry.join("new").exists());
    }
}
