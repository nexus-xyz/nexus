use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use super::*;
use crate::settings::{load, save};

/// The part [`the_other_process`] plays, and the settings it changes.
const ROLE: &str = "NEXUS_TEST_SETTINGS_ROLE";
const FILE: &str = "NEXUS_TEST_SETTINGS_FILE";
/// The changes each writer makes.
const CHANGES_EACH: usize = 40;

fn settings(text: &str) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("settings.json");
    std::fs::write(&path, text).expect("settings");
    (folder, path)
}

fn saved(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("settings")).expect("JSON")
}

/// One more entry of the writer's own.
fn wake(settings: &mut Settings, role: &str, nth: usize) {
    let own = settings.pull_request_wakes.entry(format!("{role}-{nth}"));
    own.or_default().agent = true;
}

/// An app from before this module: it takes the lock, reads the file again and writes it whole.
fn older_app(path: &Path, nth: usize) {
    let Ok(_held) = hold(path, WAIT) else {
        panic!("the lock")
    };
    let mut settings = load(path);
    wake(&mut settings, "older", nth);
    save(path, &settings).expect("saved");
}

fn write_all(role: &str, path: &Path) {
    for nth in 0..CHANGES_EACH {
        let lock = match role {
            "older" => {
                older_app(path, nth);
                continue;
            }
            "service" => Lock::Needed,
            _ => Lock::IfPossible,
        };
        let done = change(path, lock, |settings| {
            wake(settings, role, nth);
            // And a value of its own that it changes each time.
            match lock {
                Lock::Needed => settings.branch_prefix = Some(format!("service-{nth}/")),
                Lock::IfPossible => settings.language = Some(format!("app-{nth}")),
            }
            Ok(())
        });
        done.expect("saved");
    }
}

/// Not a test of its own: [`other`] starts this binary with it, as another process.
#[test]
fn the_other_process() {
    if let (Ok(role), Some(path)) = (std::env::var(ROLE), std::env::var_os(FILE)) {
        write_all(&role, Path::new(&path));
    }
}

fn other(role: &str, path: &Path) -> Child {
    nexus_workbench::process::command(std::env::current_exe().expect("this binary"))
        .args(["--exact", "settings_file::tests::the_other_process"])
        .env(ROLE, role)
        .env(FILE, path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("another process")
}

/// The app, its service and an older app write at the same time, each in a process of its own.
#[test]
fn processes_that_write_at_once_lose_no_change() {
    let (_folder, path) = settings(r#"{"org":"acme"}"#);
    let others = ["service", "older"].map(|role| other(role, &path));
    write_all("app", &path);
    for process in others {
        let end = process.wait_with_output().expect("its end");
        let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert!(end.status.success(), "{}{}", said(&end.stdout), said(&end.stderr));
    }
    let now = load(&path);
    for role in ["app", "service", "older"] {
        let kept = (0..CHANGES_EACH).filter(|nth| now.pull_request_wakes.contains_key(&format!("{role}-{nth}")));
        assert_eq!(kept.count(), CHANGES_EACH, "{role}");
    }
    let last = CHANGES_EACH - 1;
    assert_eq!(now.branch_prefix, Some(format!("service-{last}/")));
    assert_eq!(now.language, Some(format!("app-{last}")));
    assert_eq!(now.org.as_deref(), Some("acme"));
}

/// A writer that takes the lock again and again does not keep it from one that waits.
#[test]
fn a_wait_gets_the_lock_from_a_writer_that_takes_it_again_and_again() {
    let (_folder, path) = settings("{}");
    let done = Arc::new(AtomicBool::new(false));
    let (first, holds) = std::sync::mpsc::channel();
    let writer = std::thread::spawn({
        let (path, done) = (path.clone(), done.clone());
        move || {
            while !done.load(Ordering::SeqCst) {
                let Ok(_held) = hold(&path, WAIT) else {
                    panic!("the writer's lock")
                };
                let _ = first.send(());
                // A slow save. The lock is free only between two of them.
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    });
    holds.recv().expect("the writer holds the lock");
    let waited = hold(&path, WAIT).is_ok();
    done.store(true, Ordering::SeqCst);
    writer.join().expect("the writer");
    assert!(waited, "the wait got the lock");
}

/// The app and the service can be of different versions.
#[test]
fn a_change_keeps_what_this_build_does_not_know() {
    let text = r#"{"org":"acme","aNewerSetting":{"kept":1},"pullRequestWakes":{"t1":{"on":true,"newer":"kept"}}}"#;
    let (_folder, path) = settings(text);
    change(&path, Lock::Needed, |_| Ok(())).expect("read");
    assert_eq!(
        std::fs::read_to_string(&path).expect("settings"),
        text,
        "nothing changed"
    );

    change(&path, Lock::Needed, |settings| {
        wake(settings, "t", 2);
        settings.pull_request_wakes.entry("t1".into()).or_default().agent = true;
        Ok(())
    })
    .expect("saved");
    let now = saved(&path);
    assert_eq!(now["aNewerSetting"]["kept"], 1);
    assert_eq!(now["pullRequestWakes"]["t1"]["newer"], "kept");
    assert_eq!(now["pullRequestWakes"]["t1"]["agent"], true);
    assert_eq!(now.as_object().expect("an object").len(), 3, "no default was written");

    change(&path, Lock::Needed, |settings| {
        settings.pull_request_wakes.remove("t-2");
        Ok(())
    })
    .expect("saved");
    let wakes = load(&path).pull_request_wakes;
    assert!(wakes.contains_key("t1") && !wakes.contains_key("t-2"));
}

#[test]
fn a_change_in_a_list_keeps_what_this_build_does_not_know_of_each_entry() {
    let server = |name: &str| json!({"name": name, "command": "x", "newer": name});
    let list = json!({"mcpServers": [server("a"), server("b"), server("c")]});
    let (_folder, path) = settings(&list.to_string());
    let edit = |edit: &dyn Fn(&mut Settings)| {
        let done = change(&path, Lock::Needed, |settings| {
            edit(settings);
            Ok(())
        });
        done.expect("saved");
        let servers = saved(&path)["mcpServers"].as_array().expect("a list").clone();
        let field = |entry: &Value, name: &str| entry[name].as_str().unwrap_or("none").to_owned();
        let shown = servers
            .iter()
            .map(|entry| (field(entry, "name"), field(entry, "newer")));
        shown.map(|(name, newer)| format!("{name}:{newer}")).collect::<Vec<_>>()
    };
    assert_eq!(
        edit(&|settings| settings.mcp_servers[1].enabled = false),
        ["a:a", "b:b", "c:c"]
    );
    assert_eq!(saved(&path)["mcpServers"][1]["enabled"], false);
    assert_eq!(edit(&|settings| settings.mcp_servers.swap(0, 2)), ["c:c", "b:b", "a:a"]);
    assert_eq!(edit(&|settings| drop(settings.mcp_servers.remove(0))), ["b:b", "a:a"]);
    let added = edit(&|settings| {
        let mut new = settings.mcp_servers[0].clone();
        new.name = "d".into();
        settings.mcp_servers.push(new);
    });
    assert_eq!(added, ["b:b", "a:a", "d:none"]);
}

#[test]
fn a_file_that_does_not_read_is_left_alone() {
    let (_folder, path) = settings("{ broken");
    let refused = change(&path, Lock::IfPossible, |settings| {
        settings.org = None;
        Ok(())
    });
    assert!(refused.is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("settings"), "{ broken");
}

/// `load` in the middle of a change neither waits for it nor writes over it.
#[test]
fn a_read_never_waits_for_a_change() {
    let (_folder, path) = settings(r#"{"gatewayUrl":"https://api.nexus.xyz"}"#);
    let (now, read) = change(&path, Lock::Needed, |settings| {
        settings.org = Some("acme".into());
        Ok(load(&path))
    })
    .expect("saved");
    assert_eq!(read.gateway_url, now.gateway_url);
    assert_eq!(saved(&path)["org"], "acme");
    assert_eq!(saved(&path)["gatewayUrl"], now.gateway_url.expect("a Gateway"));
}
