use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use nexus_workbench::agent_sandbox::ProbeEnd;
use nexus_workbench::process::{self, Spawn};

use super::{Plan, Policy, SANDBOX_EXEC, SessionAgent, Use, classify, wrap};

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

#[test]
fn seatbelt_keeps_the_way_to_a_closed_file_in_place() {
    // Each shell script gets the parent folder of the closed file (or a link to it) and a free name beside it.
    // Perl reaches the system calls that no command line tool offers: a swap of two names and a clone of a folder.
    let ways = [
        ("move", "/bin/mv \"$1\" \"$2\""),
        (
            "swap",
            "/bin/mkdir \"$2\" && /usr/bin/perl -e 'exit(syscall(488, -2, $ARGV[0], -2, $ARGV[1], 2) ? 1 : 0)' \"$1\" \"$2\"",
        ),
        (
            "clone",
            "/usr/bin/perl -e 'exit(syscall(462, -2, $ARGV[0], -2, $ARGV[1], 0) ? 1 : 0)' \"$1\" \"$2\"",
        ),
        ("link", "/bin/mv \"$3\" \"$2\""),
        ("second name", "/bin/ln \"$1/token\" \"$2\""),
        (
            "clone of the file",
            "/usr/bin/perl -e 'exit(syscall(462, -2, $ARGV[0], -2, $ARGV[1], 0) ? 1 : 0)' \"$1/token\" \"$2\"",
        ),
    ];
    for sandboxed in [false, true] {
        for (name, script) in ways {
            let temp = tempfile::tempdir().expect("a folder");
            let root = temp.path().canonicalize().expect("its real path");
            let (data, other, link) = (root.join("data"), root.join("other"), root.join("link"));
            fs::create_dir(&data).expect("data folder");
            fs::write(data.join("token"), "closed words").expect("closed file");
            fs::write(data.join("plain"), "plain words").expect("open file");
            std::os::unix::fs::symlink(&data, &link).expect("a link to the folder");
            let plan = Plan {
                files: vec![link.join("token")],
                ..Plan::default()
            };
            let mut spawn = Spawn {
                program: "/bin/sh".into(),
                args: ["-c", script, name]
                    .into_iter()
                    .map(String::from)
                    .chain([&data, &other, &link].map(|path| path.display().to_string()))
                    .collect(),
                env: Default::default(),
                cwd: root.clone(),
            };
            if sandboxed {
                spawn = super::sandboxed(spawn, &plan);
            }
            let output = process::command(&spawn.program)
                .args(&spawn.args)
                .output()
                .expect("run the script");
            let errors = String::from_utf8_lossy(&output.stderr);
            // Outside the sandbox each way works, so a refusal inside comes from the sandbox.
            assert_eq!(
                output.status.success(),
                !sandboxed,
                "{name}, sandboxed={sandboxed}: {errors}"
            );
            if sandboxed {
                assert!(data.join("token").is_file() && link.is_symlink(), "{name}");
                assert!(!other.join("token").exists() && !other.is_file(), "{name}");
            }
        }
    }
}

#[test]
fn seatbelt_leaves_other_work_beside_a_closed_file_alone() {
    let temp = tempfile::tempdir().expect("a folder");
    let root = temp.path().canonicalize().expect("its real path");
    fs::create_dir_all(root.join("project/src")).expect("a project");
    fs::write(root.join("token"), "closed words").expect("closed file");
    fs::write(root.join("project/src/main"), "plain words").expect("open file");
    // An open folder in a closed one, such as an agent's worktree.
    fs::create_dir_all(root.join("closed/open")).expect("an open folder");
    let plan = Plan {
        closed: vec![root.join("closed")],
        open: vec![root.join("closed/open")],
        files: vec![root.join("token")],
        ..Plan::default()
    };
    // `cd` in `sh` looks at each folder on the way, and the closed one refuses that. So the open folder has its full path.
    let script = "set -eu; cd \"$1\"; open=\"$1/closed/open\"; /bin/mv project moved; /bin/cp -cR moved copy; \
                  /bin/rm -r moved; /bin/cp -cR copy \"$open/copy\"; /bin/cp -cR \"$open/copy\" \"$open/again\"; \
                  /bin/ln \"$open/again/src/main\" \"$open/second\"; /bin/mv \"$open/again\" \"$open/moved\"; \
                  /bin/rm -r \"$open/moved\"; /bin/cat \"$open/second\"";
    let spawn = Spawn {
        program: "/bin/sh".into(),
        args: ["-c", script, "work", &root.display().to_string()]
            .map(String::from)
            .to_vec(),
        env: Default::default(),
        cwd: root.clone(),
    };
    let spawn = super::sandboxed(spawn, &plan);
    let output = process::command(&spawn.program)
        .args(&spawn.args)
        .output()
        .expect("run the script");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"plain words");
}
