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
            answers: &crate::claude_trust::allowed::of_folder(SessionAgent::Vibe, root),
            kept: Path::new("unused"),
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
                    env: HashMap::from([("VIBE_HOME".into(), root_profile().to_string_lossy().into_owned())]),
                },
                None,
            )
            .expect("prepare process")
            .expect("startup directory");
        assert!(!directory.path().starts_with(folder));
    }
    driver
}

fn root_profile() -> PathBuf {
    std::env::temp_dir().join("vibe-fixture-profile")
}

fn trust(driver: &mut dyn Protocol, input: &Value, answer: &str) -> Vec<Out> {
    reply(driver, input, json!({ "trust_status": answer }))
}

fn allow_account(driver: &mut dyn Protocol, out: &[Out]) -> Vec<Out> {
    assert_eq!(methods(out), ["_account/read"]);
    reply(driver, &sent(out)[0], json!({"plan": {"kind": "chat"}}))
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
    let out = allow_account(driver.as_mut(), &out);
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
fn a_trusted_session_opens_without_an_account_read_until_its_first_prompt() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    create(&cwd.join(".vibe/config.toml"), "active_model = 'test'\n");
    let mut driver = setup(&cwd, &cwd, Some(true), false);
    let out = begin(driver.as_mut(), true);
    assert_eq!(methods(&out), ["session/new"]);
    let out = reply(driver.as_mut(), &sent(&out)[0], opened_result());
    assert!(out.iter().any(|out| matches!(out, Out::Init { .. })));
    assert!(methods(&out).is_empty());
    let out = say(driver.as_mut());
    assert_eq!(methods(&allow_account(driver.as_mut(), &out)), ["session/prompt"]);
}

#[test]
fn project_settings_added_during_the_account_read_still_block_the_prompt() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let mut driver = setup(&cwd, &cwd, None, false);
    assert!(say(driver.as_mut()).is_empty());
    let open = begin(driver.as_mut(), true);
    let account = reply(driver.as_mut(), &request(&open, "session/new"), opened_result());
    assert!(!account.iter().any(|out| matches!(out, Out::Init { .. })));
    let file = cwd.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    let out = allow_account(driver.as_mut(), &account);
    assert_eq!(methods(&out), ["_trust/status"]);
    refused(&trust(driver.as_mut(), &sent(&out)[0], "trusted"), &file);
}

fn interrupt_check(driver: &mut dyn Protocol) {
    let out = driver.say(Say::Interrupt { request: "stop".into() });
    assert_eq!(out, [Out::ProtocolWake]);
    let now = tokio::time::Instant::now();
    assert!(driver.wake_at(now).is_some_and(|at| at <= tokio::time::Instant::now()));
}

fn replacement(driver: &mut dyn Protocol) {
    let out = driver.say(Say::User {
        text: "replacement message".into(),
        images: Vec::new(),
    });
    assert!(out.iter().any(|out| matches!(out, Out::TurnQueued(_))));
}

fn finished_interrupt(driver: &mut dyn Protocol) {
    let out = driver.quiet();
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert!(methods(&out).iter().all(|method| method == "session/cancel"));
}

fn replacement_prompt(driver: &mut dyn Protocol, checking: &[Out]) -> Vec<Out> {
    let out = trust(driver, &request(checking, "_trust/status"), "untrusted");
    assert_eq!(methods(&out), ["session/prompt"]);
    let outgoing = sent(&out);
    let content = outgoing[0]["params"]["prompt"].as_array().expect("prompt content");
    assert!(content.iter().any(|part| part["text"] == "replacement message"));
    assert!(driver.quiet().is_empty());
    out
}

#[test]
fn replacing_stopped_input_keeps_the_opening_and_sends_only_the_replacement() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let path = cwd.join(".vibe/config.toml");

    for before_open in [true, false] {
        if before_open {
            create(&path, "active_model = 'test'\n");
        }
        let mut driver = setup(&cwd, &cwd, None, false);
        assert!(say(driver.as_mut()).is_empty());
        let initial = begin(driver.as_mut(), true);
        let checking = if before_open {
            initial
        } else {
            create(&path, "active_model = 'test'\n");
            reply(driver.as_mut(), &request(&initial, "session/new"), opened_result())
        };
        interrupt_check(driver.as_mut());
        replacement(driver.as_mut());
        assert!(trust(driver.as_mut(), &request(&checking, "_trust/status"), "untrusted").is_empty());
        finished_interrupt(driver.as_mut());
        let continued = driver.quiet();
        let account = if before_open {
            let post = reply(driver.as_mut(), &request(&continued, "session/new"), opened_result());
            trust(driver.as_mut(), &request(&post, "_trust/status"), "untrusted")
        } else {
            continued
        };
        assert!(!account.iter().any(|out| matches!(out, Out::Init { .. })));
        let checking_prompt = allow_account(driver.as_mut(), &account);
        let out = replacement_prompt(driver.as_mut(), &checking_prompt);
        assert!(matches!(out.as_slice(), [Out::Init { .. }, Out::Reply(_)]));
        fs::remove_file(&path).expect("clear fixture settings");
    }
}

#[test]
fn a_refusal_after_stop_sends_no_prompt() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let file = cwd.join(".vibe/config.toml");
    create(&file, "active_model = 'test'\n");
    let mut driver = setup(&cwd, &cwd, None, false);
    assert!(say(driver.as_mut()).is_empty());
    let checking = begin(driver.as_mut(), true);
    interrupt_check(driver.as_mut());
    replacement(driver.as_mut());
    assert!(trust(driver.as_mut(), &request(&checking, "_trust/status"), "trusted").is_empty());
    finished_interrupt(driver.as_mut());
    refused(&driver.quiet(), &file);
}

#[test]
fn stop_during_the_prompt_check_cannot_send_the_cancelled_input() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("fixture path");
    let mut driver = setup(&cwd, &cwd, None, false);
    let open = begin(driver.as_mut(), true);
    reply(driver.as_mut(), &request(&open, "session/new"), opened_result());
    create(&cwd.join(".vibe/config.toml"), "active_model = 'test'\n");

    let account = say(driver.as_mut());
    let checking = allow_account(driver.as_mut(), &account);
    interrupt_check(driver.as_mut());
    replacement(driver.as_mut());
    assert!(trust(driver.as_mut(), &request(&checking, "_trust/status"), "untrusted").is_empty());
    let out = driver.quiet();
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
    assert!(!methods(&out).contains(&"session/prompt".to_owned()));
    replacement_prompt(driver.as_mut(), &out);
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
