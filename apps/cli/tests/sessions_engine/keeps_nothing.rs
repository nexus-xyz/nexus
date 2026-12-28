//! `nexus sessions` on a computer whose organization keeps nothing on it.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;

use nexus_cli::{Context, Terminal, run_cli};
use nexus_host::keeps_nothing::REFUSAL;

use super::*;

const ARGS: &str = "NEXUS_TEST_ARGS";
const PROGRAM: &str = "NEXUS_TEST_PROGRAM";
/// In the home folder: the policy is off while this file is there.
const KEEP_NOTHING: &str = "keep-nothing";

fn allows_local_cache() -> bool {
    !std::env::var_os("HOME").is_some_and(|home| Path::new(&home).join(KEEP_NOTHING).exists())
}

/// Not a test of its own: [`program`] runs this binary with it, as `nexus` on a computer with the test's policy.
#[test]
fn the_program() {
    let env: HashMap<String, String> = std::env::vars().collect();
    let (Some(args), Some(program)) = (env.get(ARGS), env.get(PROGRAM)) else {
        return;
    };
    let args: Vec<String> = args.lines().map(String::from).collect();
    let program = PathBuf::from(program);
    nexus_host::keeps_nothing::set_policy(allows_local_cache);
    let main = move || {
        if let Some(code) = nexus_cli::sessions::serve_engine(&args) {
            return code;
        }
        let context = Context {
            config_path: env["NEXUS_CONFIG"].clone().into(),
            io: Box::new(Terminal::default()),
            color: false,
            env,
            poll_ms: None,
            hostname: None,
            cwd: std::env::current_dir().expect("a folder"),
            interactive: false,
            exe_path: Some(program),
            columns: None,
            picker: false,
        };
        run_cli(&args, &context)
    };
    // As much room as the program's own main thread has.
    let main = std::thread::Builder::new().stack_size(8 << 20).spawn(main);
    std::process::exit(main.expect("a thread").join().expect("its exit code"));
}

/// A `nexus` that reads the test's policy.
fn program(home: &Home) -> PathBuf {
    let path = home.0.join("nexus-with-policy");
    let this = std::env::current_exe().expect("test binary");
    let test = "sessions_engine::keeps_nothing::the_program";
    let script = format!(
        "#!/bin/sh\n{PROGRAM}=\"$0\" {ARGS}=\"$(printf '%s\\n' \"$@\")\" exec '{}' --exact {test} --nocapture\n",
        this.display()
    );
    std::fs::write(&path, script).expect("the program");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("its mode");
    path
}

#[test]
fn no_session_starts_and_the_saved_ones_can_be_read() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let home = Home::new("nothing", &gateway(&runtime));
    let nexus = program(&home);
    let policy = home.0.join("home").join(KEEP_NOTHING);
    let start = ["sessions", "start", "write a file", "--agent", "claude", "--folder"];

    std::fs::write(&policy, "").expect("the policy");
    let refused = home.run(&nexus, &start);
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(text(&refused).contains(REFUSAL), "{refused:?}");
    assert!(!home.engine().exists(), "a refused start leaves nothing on disk");

    // A session from before the organization said so.
    std::fs::remove_file(&policy).expect("no policy");
    let started = home.run(&nexus, &start);
    assert!(started.status.success(), "{started:?}\n{}", home.log());
    let listed = home.answer(&["sessions", "list", "--json"]);
    let id = listed["sessions"][0]["id"].as_str().expect("an id").to_owned();

    std::fs::write(&policy, "").expect("the policy");
    let refused = home.run(&nexus, &start);
    assert!(text(&refused).contains(REFUSAL), "{refused:?}");
    let listed = home.run(&nexus, &["sessions", "list"]);
    assert!(listed.status.success() && text(&listed).contains(&id), "{listed:?}");
    let shown = home.run(&nexus, &["sessions", "show", &id]);
    assert!(
        shown.status.success() && text(&shown).contains("write a file"),
        "{shown:?}"
    );
}
