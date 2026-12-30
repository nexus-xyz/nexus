//! `nexus runner`: what it checks before it connects. The line to Gateway and the jobs are tested in nexus-client.

use std::collections::HashMap;
use std::path::PathBuf;

use nexus_cli::{Capture, Captured, Context, run_cli};

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-runner-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn run(cwd: PathBuf, env: &[(&str, &str)], argv: &[&str]) -> Run {
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = Context {
        config_path: cwd.join("config.json"),
        io: Box::new(capture.clone()),
        color: false,
        env: env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<HashMap<_, _>>(),
        poll_ms: Some(0),
        hostname: Some("build-box".into()),
        cwd,
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    };
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let code = run_cli(&argv, &ctx);
    let out = capture.0.out.borrow().join("\n");
    let err = capture.0.err.borrow().join("\n");
    Run { code, out, err }
}

fn script(dir: &std::path::Path, mode: u32) -> &'static str {
    std::fs::write(dir.join("dispatch.sh"), "#!/bin/sh\nexit 0\n").expect("script");
    // Windows has no execute bit: there every file passes the runner's check.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join("dispatch.sh"), std::fs::Permissions::from_mode(mode)).expect("mode");
    }
    #[cfg(not(unix))]
    let _ = mode;
    "dispatch.sh"
}

#[test]
fn it_refuses_to_start_without_a_token_and_says_how_to_get_one() {
    let dir = dir("no-token");
    let script = script(&dir, 0o755);
    let got = run(dir, &[], &["runner", script]);
    assert_eq!(got.code, 1);
    assert!(got.err.contains("NEXUS_RUNNER_TOKEN is not set"), "{}", got.err);
    assert!(got.err.contains("organization's settings"), "{}", got.err);
}

#[test]
fn an_api_key_is_not_a_runner_token() {
    let dir = dir("api-key");
    let script = script(&dir, 0o755);
    let got = run(dir, &[("NEXUS_RUNNER_TOKEN", "nx_abc")], &["runner", script]);
    assert_eq!(got.code, 1);
    assert!(got.err.contains("start with nxr_"), "{}", got.err);
}

#[test]
fn it_needs_a_script_that_exists_and_runs() {
    let token = [("NEXUS_RUNNER_TOKEN", "nxr_abc")];
    let got = run(dir("no-arg"), &token, &["runner"]);
    assert_eq!(got.code, 2);
    assert!(got.err.contains("Give the dispatch script"), "{}", got.err);

    let got = run(dir("missing"), &token, &["runner", "nope.sh"]);
    assert_eq!(got.code, 1);
    assert!(got.err.contains("no dispatch script"), "{}", got.err);

    // A file without the execute bit, which only Unix has.
    #[cfg(unix)]
    {
        let dir = dir("plain-file");
        let script = script(&dir, 0o644);
        let got = run(dir, &token, &["runner", script]);
        assert_eq!(got.code, 1);
        assert!(got.err.contains("chmod +x"), "{}", got.err);
    }
}

#[test]
fn concurrency_is_a_number_from_one_up() {
    let token = [("NEXUS_RUNNER_TOKEN", "nxr_abc")];
    for bad in ["0", "many", "-2", "1000"] {
        let dir = dir("concurrency");
        let script = script(&dir, 0o755);
        let got = run(dir, &token, &["runner", script, &format!("--concurrency={bad}")]);
        assert_eq!(got.code, 2, "{bad}: {}", got.err);
        assert!(got.err.contains("--concurrency"), "{}", got.err);
    }
}

#[test]
fn help_needs_no_token_and_shows_the_contract() {
    let got = run(dir("help"), &[], &["runner", "--help"]);
    assert_eq!(got.code, 0);
    assert!(got.out.contains("nexus runner <dispatch-script>"), "{}", got.out);
    assert!(got.out.contains("NEXUS_RUNNER_TOKEN"), "{}", got.out);
    let got = run(dir("help-json"), &[], &["runner", "help", "--json"]);
    assert_eq!(got.code, 0);
    assert!(got.out.contains("\"usage\""), "{}", got.out);
}
