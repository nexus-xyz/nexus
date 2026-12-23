//! A folder that gets a repository, its remotes, and who may ask for a name and for drafted words.

use nexus_protocol::ops::{self, Level};
use serde_json::{Value, json};

use super::super::conformance_tests::{Host, on_a_still_clock};
use super::super::watch_tests::{call, host};

async fn init(host: &mut Host, key: &str) -> Value {
    let args = json!({"session": "a", "action": {"kind": "init"}, "idempotencyKey": key});
    call(host, "runSessionGit", args).await
}

#[test]
fn a_folder_becomes_a_repository_once_and_tells_its_remotes() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let before = call(&mut host, "getSessionGit", json!({"session": "a"})).await;
        assert_eq!(before["ok"]["repository"], false, "{before}");
        let made = init(&mut host, "k1").await;
        assert_eq!(
            (&made["ok"]["repository"], &made["ok"]["remotes"]),
            (&json!(true), &json!([])),
            "{made}"
        );
        assert!(folder.join(".git").is_dir());
        let again = init(&mut host, "k2").await;
        assert_eq!(again["error"]["code"], "git_failed", "{again}");

        let config = folder.join(".git/config");
        let mut text = std::fs::read_to_string(&config).expect("a config");
        text.push_str("[remote \"disk\"]\n\turl = /srv/name.git\n[remote \"origin\"]\n\turl = https://me:secret@github.com/owner/name.git\n");
        std::fs::write(&config, text).expect("written");
        let now = call(&mut host, "getSessionGit", json!({"session": "a"})).await;
        assert_eq!(
            now["ok"]["remotes"],
            json!([{"name": "origin", "host": "github.com", "repository": "owner/name"}, {"name": "disk"}])
        );
        assert!(!now.to_string().contains("secret"));
    });
}

/// Not even with good values does a test write the settings of who runs it.
#[test]
fn a_name_goes_only_to_the_settings_that_the_engine_was_given() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let name = format!("Test {}", uuid::Uuid::new_v4().simple());
        let args = json!({"name": name, "email": "ada@example.com", "idempotencyKey": "k1"});
        let saved = call(&mut host, "setGitIdentity", args).await;
        assert_eq!(saved["ok"], json!({}), "{saved}");
        assert!(host.git_settings().contains(&name));
        let told = call(&mut host, "getGitIdentity", json!({"session": "a"})).await;
        assert_eq!(told["ok"], json!({"name": name, "email": "ada@example.com"}), "{told}");
        let own = nexus_workbench::process::command("git")
            .args(["config", "--global", "--list"])
            .output()
            .expect("git");
        assert!(!String::from_utf8_lossy(&own.stdout).contains(&name));
        // The same for the person's `gh`, which could comment and merge.
        assert!(!std::path::Path::new(&host.server.api.tool_path()).exists());
    });
}

/// The repository's own name counts.
#[test]
fn a_commit_has_the_name_that_the_repository_gives() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        init(&mut host, "k1").await;
        let config = host.folder().join(".git/config");
        let mut text = std::fs::read_to_string(&config).expect("a config");
        text.push_str("[user]\n\tname = Ada Lovelace\n\temail = ada@example.com\n");
        std::fs::write(&config, text).expect("written");
        let told = call(&mut host, "getGitIdentity", json!({"session": "a"})).await;
        assert_eq!(
            told["ok"],
            json!({"name": "Ada Lovelace", "email": "ada@example.com"}),
            "{told}"
        );
        let args = json!({"name": "Ada", "email": "nowhere", "idempotencyKey": "k2"});
        let refused = call(&mut host, "setGitIdentity", args).await;
        assert_eq!(refused["error"]["code"], "invalid_request", "{refused}");
    });
}

#[test]
fn a_draft_needs_a_session_here_and_a_sign_in() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        for (session, code) in [("a", "engine_signed_out"), ("none", "session_not_found")] {
            let refused = call(
                &mut host,
                "draftSessionText",
                json!({"session": session, "kind": "commit"}),
            )
            .await;
            assert_eq!(refused["error"]["code"], code, "{refused}");
        }
    });
}

#[test]
fn only_the_persons_own_app_may_ask() {
    let entries = ops::TABLE.iter().filter(|entry| entry.info.feature == Some("gitSetup"));
    let mut names = Vec::new();
    for entry in entries {
        assert_eq!(
            (entry.info.level, entry.info.scope),
            (Level::Internal, None),
            "{}",
            entry.info.name
        );
        names.push(entry.info.name);
    }
    assert_eq!(names, ["getGitIdentity", "setGitIdentity", "draftSessionText"]);
}
