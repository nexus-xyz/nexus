use std::{collections::HashMap, fs, path::Path};

use super::*;
use crate::claude_trust::{Place, settings_limit};
use crate::event::SessionAgent;
use crate::process::Spawn;

fn create(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("fixture parent")).expect("fixture directory");
    fs::write(path, text).expect("fixture file");
}

fn setup(root: &Path, folder: &Path, trusted: Option<bool>, resume: bool) -> Box<dyn Protocol> {
    let cwd = folder.to_str().expect("UTF-8 fixture path");
    let driver = crate::driver::protocol(SessionAgent::Vibe, &Start { cwd, resume, ..start() });
    let mut driver = if resume {
        crate::title::hide(driver)
    } else {
        crate::title::wrap(driver, "fixture")
    };
    let limit = settings_limit(SessionAgent::Vibe).expect("settings rule");
    let launch = limit(
        Place {
            trusted,
            root,
            folder,
            review: false,
        },
        &[],
    );
    if let Some(root) = launch.limited_project {
        let directory = driver
            .limit_project_settings(
                root,
                &mut Spawn {
                    program: "unused".into(),
                    args: Vec::new(),
                    cwd: folder.to_path_buf(),
                    env: HashMap::from([("VIBE_HOME".into(), root_profile(folder).to_string_lossy().into_owned())]),
                },
                None,
            )
            .expect("prepare process")
            .expect("startup directory");
        assert!(!directory.path().starts_with(folder));
    }
    driver
}

fn root_profile(cwd: &Path) -> PathBuf {
    cwd.join("unused/profile")
}

fn trust(driver: &mut dyn Protocol, input: &Value, answer: &str) -> Vec<Out> {
    reply(driver, input, json!({ "trust_status": answer }))
}

fn opened_result() -> Value {
    let mut result = config("ask", "fake", "max", &["max"]);
    result["sessionId"] = json!(SESSION);
    result
}

fn say(driver: &mut dyn Protocol) -> Vec<Out> {
    driver.say(Say::User {
        text: "hello".into(),
        images: Vec::new(),
    })
}

fn refused(outs: &[Out], file: &Path) {
    assert!(
        matches!(
            outs,
            [Out::Event(WbEvent::Error { text, .. }), Out::Terminate]
                if text.contains(&format!("project settings in {}.", file.display()))
                   && text.ends_with("Trust the project in Nexus or remove the file.")
        ),
        "{outs:?}"
    );
}

#[test]
fn limited_project_refuses_before_an_open_or_load() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let file = cwd.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    for resume in [false, true] {
        let mut driver = setup(&cwd, &cwd, None, resume);
        assert!(say(driver.as_mut()).is_empty());
        let out = begin(driver.as_mut(), true);
        assert_eq!(methods(&out), ["_trust/status"]);
        let out = trust(driver.as_mut(), &sent(&out)[0], "trusted");
        refused(&out, &file);
        assert!(say(driver.as_mut()).is_empty());
    }
}

#[test]
fn a_clear_answer_allows_open_and_prompt() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    create(&cwd.join(".vibe/config.toml"), "active_model = 'test'\n");
    let mut driver = setup(&cwd, &cwd, Some(false), true);
    assert!(say(driver.as_mut()).is_empty());
    let opening = begin(driver.as_mut(), true);
    let out = trust(driver.as_mut(), &request(&opening, "_trust/status"), "untrusted");
    assert_eq!(methods(&out), ["session/load"]);
    let out = reply(driver.as_mut(), &sent(&out)[0], opened_result());
    assert_eq!(methods(&out), ["_trust/status"]);
    let out = trust(driver.as_mut(), &sent(&out)[0], "untrusted");
    assert!(out.iter().any(|out| matches!(out, Out::Init { .. })));
    assert_eq!(methods(&out), ["_trust/status"]);
    let out = trust(driver.as_mut(), &sent(&out)[0], "untrusted");
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[tokio::test(start_paused = true)]
async fn an_expired_or_unclear_answer_refuses() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let file = cwd.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    for answer in ["missing", "late", "malformed", "error"] {
        let mut driver = setup(&cwd, &cwd, None, false);
        let out = begin(driver.as_mut(), true);
        let probe = request(&out, "_trust/status");
        let out = match answer {
            "malformed" => trust(driver.as_mut(), &probe, "unknown"),
            "error" => {
                driver.read(&json!({"jsonrpc": "2.0", "id": probe["id"], "error": {"code": -32601}}).to_string())
            }
            _ => {
                let now = tokio::time::Instant::now();
                let deadline = driver.wake_at(now).expect("check deadline");
                assert!(driver.quiet().is_empty());
                tokio::time::advance(deadline.duration_since(now)).await;
                if answer == "late" {
                    trust(driver.as_mut(), &probe, "untrusted")
                } else {
                    driver.quiet()
                }
            }
        };
        refused(&out, &file);
    }
}

#[test]
fn instructions_open_and_a_file_that_appears_during_open_is_checked() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    create(&cwd.join("AGENTS.md"), "Project instructions");
    fs::create_dir_all(cwd.join(".vibe/agents/empty")).expect("empty directory");
    create(&cwd.join(".vibe/agents/README.md"), "Fixture guidance");
    let mut driver = setup(&cwd, &cwd, None, false);
    let out = begin(driver.as_mut(), true);
    assert_eq!(methods(&out), ["session/new"]);
    let file = cwd.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    let out = reply(driver.as_mut(), &sent(&out)[0], opened_result());
    assert_eq!(methods(&out), ["_trust/status"]);
    let out = trust(driver.as_mut(), &sent(&out)[0], "trusted");
    refused(&out, &file);
}

#[test]
fn trusted_projects_continue_without_an_admission_request() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    create(&cwd.join(".vibe/config.toml"), "active_model = 'test'\n");
    let mut driver = setup(&cwd, &cwd, Some(true), false);
    let out = begin(driver.as_mut(), true);
    assert_eq!(methods(&out), ["session/new"]);
    let out = reply(driver.as_mut(), &sent(&out)[0], opened_result());
    assert!(out.iter().any(|out| matches!(out, Out::Init { .. })));
    assert_eq!(methods(&say(driver.as_mut())), ["session/prompt"]);
}

fn interrupt_check(driver: &mut dyn Protocol, probe: &Value, expect_close: bool) {
    let out = driver.say(Say::Interrupt { request: "stop".into() });
    assert_eq!(out, [Out::ProtocolWake]);
    assert!(trust(driver, probe, "untrusted").is_empty());

    let now = tokio::time::Instant::now();
    assert!(driver.wake_at(now).is_some_and(|at| at <= tokio::time::Instant::now()));
    let out = driver.quiet();
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert_eq!(out.contains(&Out::Close), expect_close);
    assert!(!out.iter().any(|out| matches!(out, Out::Init { .. })));
    assert!(methods(&out).iter().all(|method| method == "session/cancel"));
}

#[test]
fn stop_during_a_check_cannot_send_the_cancelled_input() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let path = cwd.join(".vibe/config.toml");

    create(&path, "active_model = 'test'\n");
    let mut opening = setup(&cwd, &cwd, None, false);
    assert!(say(opening.as_mut()).is_empty());
    let out = begin(opening.as_mut(), true);
    interrupt_check(opening.as_mut(), &request(&out, "_trust/status"), true);

    fs::remove_file(&path).expect("clear fixture settings");
    let mut just_opened = setup(&cwd, &cwd, None, false);
    assert!(say(just_opened.as_mut()).is_empty());
    let out = begin(just_opened.as_mut(), true);
    create(&path, "active_model = 'test'\n");
    let out = reply(just_opened.as_mut(), &request(&out, "session/new"), opened_result());
    interrupt_check(just_opened.as_mut(), &request(&out, "_trust/status"), true);

    fs::remove_file(&path).expect("clear fixture settings");
    let mut ready = setup(&cwd, &cwd, None, false);
    let out = begin(ready.as_mut(), true);
    reply(ready.as_mut(), &request(&out, "session/new"), opened_result());
    create(&path, "active_model = 'test'\n");
    let out = say(ready.as_mut());
    assert!(out.contains(&Out::ProtocolWake));
    interrupt_check(ready.as_mut(), &request(&out, "_trust/status"), false);

    let second = say(ready.as_mut());
    let out = trust(ready.as_mut(), &request(&second, "_trust/status"), "untrusted");
    assert_eq!(methods(&out), ["session/prompt"]);
}

#[test]
fn answers_for_two_directories_are_kept_separate() {
    let fixture = tempfile::tempdir().expect("project");
    let root = fixture.path().canonicalize().expect("fixture path");
    let cwd = root.join("sub");
    fs::create_dir_all(root.join(".git")).expect("repository");
    let file = root.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    create(&cwd.join(".vibe/hooks.toml"), "");
    let mut driver = setup(&root, &cwd, None, false);
    let out = begin(driver.as_mut(), true);
    let probes = sent(&out);
    let [parent, local] = probes.as_slice() else {
        panic!("{out:?}")
    };
    assert!(trust(driver.as_mut(), local, "untrusted").is_empty());
    refused(&trust(driver.as_mut(), parent, "trusted"), &file);
}

#[cfg(unix)]
#[test]
fn finding_one_candidate_does_not_hide_another() {
    let fixture = tempfile::tempdir().expect("project");
    let root = fixture.path().canonicalize().expect("fixture path");
    let cwd = root.join("sub");
    let config = root.join(".vibe/config.toml");
    create(&config, "active_model = 'test'\n");
    let path = cwd.join(".vibe");
    fs::create_dir_all(&path).expect("fixture directory");
    std::os::unix::fs::symlink(root.join("missing"), path.join("config.toml")).expect("fixture link");

    let mut driver = setup(&root, &cwd, None, false);
    let out = begin(driver.as_mut(), true);
    let probes = sent(&out);
    let [child, parent] = probes.as_slice() else {
        panic!("{out:?}")
    };
    assert!(trust(driver.as_mut(), child, "untrusted").is_empty());
    refused(&trust(driver.as_mut(), parent, "trusted"), &config);
}

#[test]
fn opening_updates_are_available_after_the_check() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    create(&cwd.join(".vibe/config.toml"), "active_model = 'test'\n");
    let mut driver = setup(&cwd, &cwd, None, false);
    let out = begin(driver.as_mut(), true);
    let open = trust(driver.as_mut(), &request(&out, "_trust/status"), "untrusted");
    let post = reply(driver.as_mut(), &request(&open, "session/new"), opened_result());
    let update = json!({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": SESSION, "update": {
            "sessionUpdate": "available_commands_update", "availableCommands": [{"name":"example","description":"fixture"}]
        }
    }});
    assert!(driver.read(&update.to_string()).is_empty());
    let out = trust(driver.as_mut(), &request(&post, "_trust/status"), "untrusted");
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Commands { commands }) if commands == &["example"]))
    );
}
