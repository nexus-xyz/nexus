//! A process that one of the app's sessions started, then detached from the session's process tree, keeps the
//! session's grant. The ancestry no longer places it in the session, and it still cannot act as the person.
//!
//! The test starts this test program again, as [`detached_client`], through a shell that carries the session's id and
//! ends at once. The client drops `NEXUS_SESSION_ID`, waits until the system has moved it out of the shell's tree, and
//! calls the socket with the session's token.

use super::super::caller::{Caller, SESSION_VAR};
use super::super::grants::{Grants, Scope};
use super::super::tests::{Answering, call};
use super::super::{IN_SESSION, tools};
use super::*;
use serde_json::json;
use std::time::Instant;

/// The session the shell carries: the one session the fake app has ([`Answering`]).
const SESSION: &str = "t_ours";
/// The variables that tell [`detached_client`] what to do: the socket, the token, and the file for its answers.
const SOCKET_VAR: &str = "NEXUS_TEST_DETACHED_SOCKET";
const TOKEN_VAR: &str = "NEXUS_TEST_DETACHED_TOKEN";
const OUT_VAR: &str = "NEXUS_TEST_DETACHED_OUT";
/// How long the client waits to leave the shell's tree. The test waits twice as long for its answers.
const WAIT: Duration = Duration::from_secs(30);

fn send(path: &Path, request: &Value) -> Value {
    let mut stream = UnixStream::connect(path).expect("connect");
    writeln!(stream, "{request}").expect("write");
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).expect("read");
    serde_json::from_str(&line).expect("json")
}

#[test]
fn a_process_that_detached_from_a_session_still_cannot_act_as_the_person() {
    // Short: a socket's path has a length limit (104 bytes on macOS).
    let dir = std::env::temp_dir().join(format!("nx-detached-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("s.sock");
    let out = dir.join("answers.json");
    let mut grants = Grants::default();
    let token = grants
        .add_as("nexus CLI in a session", Scope::Act, true, None)
        .expect("granted");
    let outside = Arc::new(Outside::new(grants));
    let host = Arc::new(Answering::new(&outside, false));
    assert_eq!(host.ours, SESSION);
    let _listening = listen(&path, outside, host.clone()).expect("listen");

    let program = std::env::current_exe().expect("this test's program");
    let status = nexus_workbench::process::command("sh")
        .arg("-c")
        .arg(r#"env -u NEXUS_SESSION_ID "$0" "$@" >/dev/null 2>&1 &"#)
        .arg(&program)
        .args(["--ignored", "--exact", "--test-threads=1"])
        .arg("outside::socket::detached_tests::detached_client")
        .env(SESSION_VAR, SESSION)
        .env(SOCKET_VAR, &path)
        .env(TOKEN_VAR, &token)
        .env(OUT_VAR, &out)
        .status()
        .expect("sh");
    assert!(status.success());

    let started = Instant::now();
    while !out.exists() {
        assert!(started.elapsed() < 2 * WAIT, "the detached client wrote nothing");
        std::thread::sleep(Duration::from_millis(50));
    }
    let answers: Value = serde_json::from_slice(&std::fs::read(&out).expect("answers")).expect("json");
    assert_eq!(answers["left"], true, "{answers}");
    assert_eq!(
        answers["start"]["result"]["structuredContent"]["error"]["code"], IN_SESSION,
        "{answers}"
    );
    assert_eq!(answers["list"]["result"]["isError"], false, "{answers}");
    assert!(host.asked.lock().expect("lock").is_empty(), "nothing asks the person");
    assert_eq!(*host.calls.lock().expect("lock"), [tools::LIST]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The client the test above starts. Run alone, it does nothing.
#[test]
#[ignore = "the detached client that a_process_that_detached_from_a_session_still_cannot_act_as_the_person starts"]
fn detached_client() {
    let (Some(path), Ok(token), Some(out)) = (
        std::env::var_os(SOCKET_VAR),
        std::env::var(TOKEN_VAR),
        std::env::var_os(OUT_VAR),
    ) else {
        return;
    };
    let ours = |id: &str| id == SESSION;
    let started = Instant::now();
    let mut left = false;
    while started.elapsed() < WAIT {
        if !Caller::of_pid(Some(std::process::id())).in_session(ours) {
            left = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let path = PathBuf::from(path);
    let answers = if left {
        json!({
            "left": true,
            "start": send(&path, &call(&token, tools::START)),
            "list": send(&path, &call(&token, tools::LIST)),
        })
    } else {
        json!({"left": false})
    };
    let out = PathBuf::from(out);
    let partial = out.with_extension("partial");
    std::fs::write(&partial, answers.to_string()).expect("write");
    std::fs::rename(&partial, &out).expect("rename");
}
