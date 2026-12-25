//! Shared notes beyond the shared scenario: who has them, what goes to other places of the computer, and what comes
//! back for a note that does not fit.

use std::path::{Path, PathBuf};

use nexus_agent_memory::{Entry, Scope, Sharing, Source, Store};
use nexus_protocol::conformance::{AsyncTarget, SetupNote};
use nexus_protocol::shared_memory::NotePlace;
use serde_json::{Value, json};

use super::actions_tests::{joins, service};
use super::agents_tests::Codex;
use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame};
use crate::server::Peer;

fn store(host: &Host) -> Store {
    let store = host.server.api.workbench().shared_memory();
    store.expect("the test's own notes")
}

fn save(host: &Host, scope: Scope, text: &str) -> Entry {
    let source = Source::Session {
        agent: "claude".into(),
        session: "s".into(),
    };
    store(host).remember(scope, source, text).expect("saved")
}

/// The notes of a scenario's setup.
pub(super) fn saves(host: &Host, notes: &[SetupNote]) {
    store(host).set_enabled(true).expect("on");
    for SetupNote { text, place } in notes {
        let scope = match place {
            NotePlace::Repository { repository } => Scope::Repository(repository.clone()),
            _ => Scope::Shared,
        };
        save(host, scope, text);
    }
}

/// An agent saves a note, or rewrites the one with the text `was`, as its own tools do.
pub(super) fn agent_writes(host: &Host, note: &Value) {
    let (store, text) = (store(host), note["text"].as_str().expect("a text"));
    let entries = store.entries(None).expect("the notes");
    match entries.iter().find(|entry| note["was"] == *entry.text) {
        Some(entry) => assert!(store.edit(None, Sharing::Shared, entry.id, text).expect("written")),
        None => drop(save(host, Scope::Shared, text)),
    }
}

/// The app's own service, with an app on this computer and shared memory on.
async fn on() -> Host {
    let mut host = service().await;
    store(&host).set_enabled(true).expect("on");
    let features = joins(&mut host, Peer::Local).await;
    assert!(features.as_array().expect("features").contains(&json!("sharedMemory")));
    host
}

/// The computer's own folder, for what a test puts there.
fn root(host: &Host) -> &Path {
    host.folder().parent().expect("a folder")
}

fn repository(folder: &Path) -> PathBuf {
    std::fs::create_dir_all(folder).expect("a folder");
    let mut git = nexus_workbench::process::command("git");
    let made = git.arg("init").arg("-q").current_dir(folder).status();
    assert!(made.expect("git").success());
    folder.canonicalize().expect("a folder")
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a path")
}

/// The notes are the person's own. An agent's tokens open no connection at all, a client through Gateway can be a
/// guest or another device, and a cloud machine has a copy that nobody edits.
#[test]
fn only_an_app_on_the_persons_own_computer_has_the_notes() {
    on_a_still_clock(async {
        for (local, peer) in [(true, Peer::Relayed), (false, Peer::Local)] {
            let mut host = service().await;
            store(&host).set_enabled(true).expect("on");
            if !local {
                std::sync::Arc::get_mut(&mut host.server).expect("no client yet").local = None;
            }
            let features = joins(&mut host, peer).await;
            assert!(!features.as_array().expect("features").contains(&json!("sharedMemory")));
            let place = json!({"kind": "everywhere"});
            for (name, args) in [
                ("watchSharedMemory", json!({})),
                ("listNotes", json!({})),
                ("addNote", json!({"text": "Hi", "place": place, "idempotencyKey": "k"})),
            ] {
                let refused = call(&mut host, name, args).await;
                assert_eq!(refused["error"]["code"], "unknown_call", "{name}: {refused}");
            }
            assert!(store(&host).all_entries().expect("the notes").entries.is_empty());
        }
        let mut host = service().await;
        for token in host.sessions["a"].holds_tokens() {
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            assert_eq!(frame(&mut host).await["error"]["code"], "invalid_token");
        }
    });
}

/// The app names the repositories by the project folders on the computer, and finds the ones that are gone.
#[test]
fn the_notes_of_a_repository_that_moved_go_to_its_new_folder() {
    on_a_still_clock(async {
        let mut host = on().await;
        let folder = repository(&root(&host).join("app"));
        let added = json!({"folder": text(&folder), "picked": true, "idempotencyKey": "project"});
        assert!(call(&mut host, "addProject", added).await["ok"].is_object());
        let old = format!("git:{}", root(&host).join("was here/.git").display());
        save(&host, Scope::Repository(old.clone()), "One");
        save(&host, Scope::Repository(old.clone()), "Two");

        let all = call(&mut host, "listNoteRepositories", json!({})).await;
        let all = all["ok"]["repositories"].as_array().expect("repositories").clone();
        let gone = all.iter().find(|one| one["repository"] == *old).expect("the old one");
        assert_eq!((&gone["gone"], &gone["notes"]), (&json!(true), &json!(2)));
        let here = all.iter().find(|one| one["repository"] != *old).expect("the project's");
        assert_eq!((&here["gone"], &here["notes"]), (&Value::Null, &json!(0)));
        assert_eq!(here["folders"], json!([text(&folder)]));

        let to = json!({"repository": old, "folder": text(&folder), "idempotencyKey": "move"});
        assert_eq!(call(&mut host, "moveNotes", to).await["ok"]["notes"], 2);
        let place = json!({"kind": "folder", "folder": text(&folder)});
        let moved = call(&mut host, "listNotes", json!({"place": place})).await;
        assert_eq!(moved["ok"]["total"], 2, "{moved}");
        assert_eq!(moved["ok"]["notes"][0]["place"]["repository"], here["repository"]);
    });
}

#[test]
fn notes_come_from_an_agents_own_memory_and_go_to_it_and_to_a_file() {
    on_a_still_clock(async {
        let mut host = service().await;
        let codex = root(&host).join("codex");
        std::fs::create_dir(&codex).expect("a folder");
        std::fs::write(codex.join("AGENTS.md"), "Answer in French.").expect("a file");
        let played = Codex::default();
        played.0.lock().expect("the stand-in").folder = Some(codex.clone());
        played.moves_in(&mut host);
        store(&host).set_enabled(true).expect("on");
        joins(&mut host, Peer::Local).await;

        let import = json!({"agent": "codex", "idempotencyKey": "import"});
        assert_eq!(call(&mut host, "importNotes", import).await["ok"]["notes"], 1);
        let note = call(&mut host, "listNotes", json!({})).await["ok"]["notes"][0].clone();
        assert_eq!((&note["savedBy"], &note["agent"]), (&json!("import"), &json!("codex")));

        save(&host, Scope::Shared, "Use pnpm.");
        let export = json!({"to": {"kind": "agent", "agent": "codex"}, "idempotencyKey": "export"});
        assert_eq!(
            call(&mut host, "exportNotes", export).await["ok"]["notes"],
            1,
            "not its own"
        );
        let written = std::fs::read_to_string(codex.join("AGENTS.md")).expect("a file");
        assert!(
            written.contains("Answer in French.") && written.contains("Use pnpm."),
            "{written}"
        );

        let file = root(&host).join("notes.md");
        let export = json!({"to": {"kind": "file", "path": text(&file)}, "idempotencyKey": "file"});
        assert_eq!(call(&mut host, "exportNotes", export).await["ok"]["notes"], 2);
        let written = std::fs::read_to_string(file).expect("a file");
        assert!(
            written.contains("Answer in French.") && written.contains("Use pnpm."),
            "{written}"
        );
        for path in ["notes.md", "/"] {
            let export = json!({"to": {"kind": "file", "path": path}, "idempotencyKey": path});
            let refused = call(&mut host, "exportNotes", export).await;
            assert_eq!(refused["error"]["param"], "to", "{path}: {refused}");
        }
    });
}

/// An app that saw only the start of a note would drop the rest with its edit.
#[test]
fn a_note_too_long_for_one_answer_is_cut_and_takes_no_edit() {
    on_a_still_clock(async {
        let mut host = on().await;
        let long = save(&host, Scope::Shared, &"é".repeat(100 << 10));
        let id = long.id.to_string();
        let shown = call(&mut host, "getNote", json!({"note": id})).await;
        assert_eq!(shown["ok"]["cut"], true);
        assert_eq!(shown["ok"]["text"].as_str().map(str::len), Some(128 << 10));
        let edit = json!({"note": id, "version": long.version(), "change": {"kind": "edit", "text": "Short"},
            "idempotencyKey": "edit"});
        let refused = call(&mut host, "changeNote", edit).await;
        assert_eq!(refused["error"]["code"], "invalid_request", "{refused}");
        assert_eq!(store(&host).all_entries().expect("the notes").entries, [long]);
    });
}

/// Its refusal has the text of the note, so no kept answer may have it.
#[test]
fn a_refused_change_leaves_no_answer_behind() {
    on_a_still_clock(async {
        let mut host = on().await;
        let seen = save(&host, Scope::Shared, "First");
        agent_writes(&host, &json!({"was": "First", "text": "Second"}));
        let edit = json!({"note": seen.id.to_string(), "version": seen.version(),
            "change": {"kind": "edit", "text": "Mine"}, "idempotencyKey": "edit"});
        let refused = call(&mut host, "changeNote", edit.clone()).await;
        assert_eq!(refused["error"]["nexus"]["current"]["text"], "Second", "{refused}");
        agent_writes(&host, &json!({"was": "Second", "text": "First"}));
        let done = call(&mut host, "changeNote", edit).await;
        assert_eq!(done["ok"]["note"], seen.id.to_string(), "{done}");
    });
}

/// A cloud session gets what a session of the project gets here. When two projects have the repository, the one that
/// shares less counts, so no note goes that the person kept back.
#[test]
fn the_notes_for_a_cloud_session_follow_the_projects_on_its_repository() {
    on_a_still_clock(async {
        let mut host = on().await;
        let mut projects = Vec::new();
        for name in ["one", "two"] {
            let folder = repository(&root(&host).join(name));
            let mut git = nexus_workbench::process::command("git");
            let origin = ["remote", "add", "origin", "git@example.com:o/r.git"];
            assert!(git.args(origin).current_dir(&folder).status().expect("git").success());
            let added = json!({"folder": text(&folder), "picked": true, "idempotencyKey": name});
            let added = call(&mut host, "addProject", added).await;
            projects.push(added["ok"]["project"]["id"].clone());
        }
        save(&host, Scope::Shared, "Everywhere");
        save(&host, Scope::Repository("remote:example.com/o/r".into()), "Here");
        let imported = Source::Native {
            agent: "claude".into(),
            profile: "/home/ada/.claude".into(),
            file: "/home/ada/.claude/notes.md".into(),
        };
        let imported = store(&host).remember(Scope::Shared, imported, "Imported");
        imported.expect("saved");

        for (chosen, goes) in [
            (["shared", "shared"], vec!["Here", "Imported", "Everywhere"]),
            (["repository", "shared"], vec!["Here"]),
            (["shared", "repository"], vec!["Here"]),
            (["repository", "off"], vec![]),
        ] {
            for (project, choice) in projects.iter().zip(chosen) {
                let key = format!("{project}{chosen:?}");
                let update = json!({"project": project, "sharedMemory": choice, "idempotencyKey": key});
                assert!(call(&mut host, "updateProject", update).await["ok"].is_object());
            }
            let asked = json!({"repository": "https://example.com/o/r"});
            let answer = call(&mut host, "readNotesForCloud", asked).await;
            let notes = answer["ok"]["notes"].as_array().expect("notes").clone();
            let texts: Vec<&str> = notes.iter().filter_map(|note| note["text"].as_str()).collect();
            assert_eq!(texts, goes, "{chosen:?}: {answer}");
            assert!(
                !answer.to_string().contains("/home/ada"),
                "a path of this computer: {answer}"
            );
        }
    });
}
