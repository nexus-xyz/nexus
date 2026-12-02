use super::*;
use crate::tools::{self, SHARING_ENV};
use serde_json::json;
use std::path::Path;
use std::process::Command;

fn git(cwd: &Path, args: &[&str]) {
    let output = Command::new("git").current_dir(cwd).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// A checkout at `root/name` whose origin is `github.com/o/name`.
fn repo(root: &Path, name: &str) -> (std::path::PathBuf, Repository) {
    let path = root.join(name);
    std::fs::create_dir(&path).unwrap();
    git(&path, &["init", "-q"]);
    git(
        &path,
        &["remote", "add", "origin", &format!("https://github.com/o/{name}.git")],
    );
    let repository = Repository::discover(&path).unwrap();
    (path, repository)
}

fn store(root: &Path) -> Store {
    let store = Store::new(root.join("memory"));
    store.set_enabled(true).unwrap();
    store
}

fn session(store: &Store, cwd: &Path, sharing: &str) -> tools::Session {
    let env = |name: &str| match name {
        tools::ROOT_ENV => Some(store.root().display().to_string()),
        tools::AGENT_ENV => Some("codex".into()),
        tools::SESSION_ENV => Some("s".into()),
        SHARING_ENV => Some(sharing.into()),
        _ => None,
    };
    tools::Session::from_mcp_env(cwd, &env).expect("memory tools")
}

#[test]
fn remember_follows_the_mode_and_says_where_it_went() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, repository) = repo(tmp.path(), "a");

    let shared = session(&store, &a, "shared");
    let saved = shared.call("remember", &json!({"text": "Use pnpm"})).unwrap();
    assert_eq!(saved["saved"], "Saved for all your projects.");
    let id = Uuid::parse_str(saved["id"].as_str().unwrap()).unwrap();
    assert_eq!(store.locate(id).unwrap(), Some(Scope::Shared));
    // An explicit repository scope keeps the note here, even in a project that shares.
    let here = shared
        .call("remember", &json!({"text": "Only here", "scope": "repository"}))
        .unwrap();
    assert_eq!(here["saved"], "Saved for o/a.");

    let only = session(&store, &a, "repository");
    let saved = only.call("remember", &json!({"text": "Local fact"})).unwrap();
    assert_eq!(saved["saved"], "Saved for o/a.");
    let id = Uuid::parse_str(saved["id"].as_str().unwrap()).unwrap();
    assert_eq!(store.locate(id).unwrap(), Some(repository.scope()));
    let refused = only
        .call("remember", &json!({"text": "Everywhere", "scope": "shared"}))
        .unwrap_err();
    assert!(refused.contains("keeps notes to its repository"), "{refused}");
    assert!(
        only.call("remember", &json!({"text": "Mine", "scope": "personal"}))
            .unwrap_err()
            .contains("Only the person")
    );
}

#[test]
fn a_repository_only_project_does_not_read_other_projects_shared_notes() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, _) = repo(tmp.path(), "a");
    let (b, _) = repo(tmp.path(), "b");
    let from_b = session(&store, &b, "shared")
        .call("remember", &json!({"text": "Shared from B"}))
        .unwrap();
    let in_b = session(&store, &b, "shared")
        .call("remember", &json!({"text": "Only in B", "scope": "repository"}))
        .unwrap();
    let personal = store.remember(Scope::Personal, Source::Person, "Mine").unwrap();

    let sharing = session(&store, &a, "shared");
    let texts = |session: &tools::Session| -> Vec<String> {
        let listed = session.call("recall", &json!({})).unwrap();
        let ids: Vec<_> = listed.as_array().unwrap().iter().map(|row| row["id"].clone()).collect();
        ids.iter()
            .map(|id| {
                session.call("recall", &json!({"id": id})).unwrap()["text"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    };
    let mut seen = texts(&sharing);
    seen.sort();
    assert_eq!(seen, ["Mine", "Shared from B"]);

    let only = session(&store, &a, "repository");
    assert_eq!(texts(&only), ["Mine"]);
    // An ID the session can't see is named in plain words, and stays.
    let hidden = only.call("recall", &json!({"id": from_b["id"]})).unwrap_err();
    assert!(hidden.contains("shared across projects"), "{hidden}");
    let elsewhere = only.call("forget", &json!({"id": in_b["id"]})).unwrap_err();
    assert!(elsewhere.contains("kept for o/b"), "{elsewhere}");
    assert!(
        store
            .locate(Uuid::parse_str(in_b["id"].as_str().unwrap()).unwrap())
            .unwrap()
            .is_some()
    );
    // Agents may edit and forget the person's notes and shared ones they can see.
    assert_eq!(
        sharing
            .call("edit", &json!({"id": personal.id, "text": "Mine, edited"}))
            .unwrap()["edited"],
        true
    );
    assert_eq!(
        sharing.call("forget", &json!({"id": from_b["id"]})).unwrap()["deleted"],
        true
    );
}

#[test]
fn the_mode_comes_from_the_launch_then_the_cli_choice_then_shares() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, repository) = repo(tmp.path(), "a");
    assert_eq!(session(&store, &a, "repository").sharing, Sharing::Repository);
    assert_eq!(session(&store, &a, "everywhere").sharing, Sharing::Repository);

    let unset = |store: &Store| {
        tools::Session::with_store(store.clone(), &a, Some("codex".into()), Some("s".into()), None)
            .unwrap()
            .sharing
    };
    assert_eq!(unset(&store), Sharing::Shared);
    store.set_sharing(&repository, Sharing::Repository).unwrap();
    assert_eq!(store.sharing(Some(&repository)).unwrap(), Sharing::Repository);
    assert_eq!(unset(&store), Sharing::Repository);
    store.set_sharing(&repository, Sharing::Shared).unwrap();
    assert_eq!(unset(&store), Sharing::Shared);
    assert!(!store.root().join("sharing.json").exists());
}

#[test]
fn startup_lists_the_repository_then_shared_then_personal_and_caps_shared() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, repository) = repo(tmp.path(), "a");
    let note = |index: u128, scope: Scope| Entry {
        id: Uuid::from_u128(index),
        scope,
        source: Source::Person,
        created_at: index as u64,
        created_at_nanos: None,
        name: Some(format!("Note {index}")),
        description: None,
        text: "Body".into(),
    };
    for index in 0..60 {
        store.write_entry(&note(1000 + index, Scope::Shared)).unwrap();
    }
    for (index, scope) in [
        (1, repository.scope()),
        (2, Scope::Personal),
        (3, repository.scope()),
        (4, Scope::Personal),
    ] {
        store.write_entry(&note(index, scope)).unwrap();
    }

    let prompt = store.instructions_for(&a, None, Sharing::Shared).unwrap();
    let rows: Vec<_> = prompt.lines().filter(|line| line.starts_with("- ")).collect();
    assert_eq!(rows.len(), 44);
    for (line, label) in [
        (0, "[repo] Note 3:"),
        (1, "[repo] Note 1:"),
        (2, "[shared] Note 1059:"),
        (41, "[shared] Note 1020:"),
        (42, "[shared] Note 4:"),
        (43, "[shared] Note 2:"),
    ] {
        assert!(rows[line].contains(label), "{}", rows[line]);
    }
    assert!(prompt.contains("More notes omitted (20)."));

    let only = store.instructions_for(&a, None, Sharing::Repository).unwrap();
    assert_eq!(only.lines().filter(|line| line.starts_with("- ")).count(), 4);
    assert!(only.contains("[repo] Note 1:") && only.contains("[shared] Note 2:"));
}

#[test]
fn move_and_copy_keep_agent_notes_shared_and_the_persons_personal() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (_, repository) = repo(tmp.path(), "a");
    let agent = Source::Session {
        agent: "claude".into(),
        session: "s".into(),
    };
    let saved = store.remember(repository.scope(), agent, "From an agent").unwrap();
    let mine = store.remember(repository.scope(), Source::Person, "From me").unwrap();

    let moved = store.move_to(saved.id, &Destination::AllProjects).unwrap().unwrap();
    assert_eq!((moved.id, moved.scope), (saved.id, Scope::Shared));
    let moved = store.move_to(mine.id, &Destination::AllProjects).unwrap().unwrap();
    assert_eq!(moved.scope, Scope::Personal);
    assert_eq!(store.all_entries().unwrap().entries.len(), 2);

    let back = Destination::Repository(repository.key().to_string());
    let copy = store.copy_to(saved.id, &back).unwrap().unwrap();
    assert_ne!(copy.id, saved.id);
    assert_eq!(copy.scope, repository.scope());
    assert_eq!(copy.text, "From an agent");
    assert_eq!(store.all_entries().unwrap().entries.len(), 3);
    assert!(store.move_to(Uuid::new_v4(), &back).unwrap().is_none());
}

#[test]
fn off_refuses_every_tool_and_keeps_notes_out_of_the_prompt() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, repository) = repo(tmp.path(), "a");
    let (_, other) = repo(tmp.path(), "b");
    let note = store
        .remember(repository.scope(), Source::Person, "Existing project note")
        .unwrap();
    store
        .remember(Scope::Personal, Source::Person, "Personal note")
        .unwrap();
    store.set_sharing(&repository, Sharing::Off).unwrap();

    let cli = tools::Session::with_store(store.clone(), &a, None, None, None).unwrap();
    for session in [session(&store, &a, "off"), cli] {
        assert_eq!(session.sharing, Sharing::Off);
        for name in tools::NAMES {
            assert_eq!(
                session.call(name, &json!({"id": note.id, "text": "Changed"})),
                Err(tools::PROJECT_OFF.into()),
            );
        }
    }
    assert!(store.instructions(&a, Some("Memory tools")).unwrap().is_empty());
    assert!(
        store
            .instructions_for(&a, Some("Memory tools"), Sharing::Off)
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .entries_for(Some(&repository), Sharing::Off)
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(store.all_entries().unwrap().entries.len(), 2);
    assert_eq!(store.sharing(Some(&other)).unwrap(), Sharing::Shared);
}

#[test]
fn a_broken_choices_file_keeps_sessions_to_their_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, repository) = repo(tmp.path(), "a");
    std::fs::write(store.root().join("sharing.json"), "{ truncated").unwrap();
    assert!(store.sharing(Some(&repository)).is_err());
    assert_eq!(store.sharing_or_repository(Some(&repository)), Sharing::Repository);
    let unset = tools::Session::with_store(store.clone(), &a, None, None, None).unwrap();
    assert_eq!(unset.sharing, Sharing::Repository);
    // A save never writes over choices it could not read.
    assert!(store.set_sharing(&repository, Sharing::Shared).is_err());
    assert_eq!(
        std::fs::read_to_string(store.root().join("sharing.json")).unwrap(),
        "{ truncated"
    );
}

#[test]
fn invalid_stored_values_keep_other_choices_and_survive_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (_, unknown) = repo(tmp.path(), "a");
    let (_, broken) = repo(tmp.path(), "b");
    let (_, off) = repo(tmp.path(), "c");
    let (_, shared) = repo(tmp.path(), "d");
    let file = store.root().join("sharing.json");
    let original = json!({
        unknown.key(): "unknown",
        broken.key(): {"mode": "off"},
        off.key(): "off",
        shared.key(): "shared",
    });
    std::fs::write(&file, original.to_string()).unwrap();
    assert_eq!(store.sharing(Some(&unknown)).unwrap(), Sharing::Repository);
    assert_eq!(store.sharing(Some(&broken)).unwrap(), Sharing::Repository);
    assert_eq!(store.sharing(Some(&off)).unwrap(), Sharing::Off);
    assert_eq!(store.sharing(Some(&shared)).unwrap(), Sharing::Shared);
    store.set_sharing(&shared, Sharing::Repository).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(saved[unknown.key()], original[unknown.key()]);
    assert_eq!(saved[broken.key()], original[broken.key()]);
    assert_eq!(saved[off.key()], "off");
    assert_eq!(saved[shared.key()], "repository");
}

#[test]
fn export_markdown_keeps_the_selected_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (_, repository) = repo(tmp.path(), "a");
    store
        .remember(Scope::Personal, Source::Person, "Personal fixture")
        .unwrap();
    store
        .remember(repository.scope(), Source::Person, "Repository fixture")
        .unwrap();
    store
        .remember(Scope::Shared, Source::Person, "Everywhere fixture")
        .unwrap();
    let (_, other) = repo(tmp.path(), "b");
    store
        .remember(other.scope(), Source::Person, "Other repository fixture")
        .unwrap();
    let file = tmp.path().join("scope.md");
    assert_eq!(store.export_scope_markdown(&repository.scope(), &file).unwrap(), 1);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("Personal fixture"));
    assert_eq!(store.export_scope_markdown(&Scope::Personal, &file).unwrap(), 2);
    let markdown = std::fs::read_to_string(&file).unwrap();
    assert_eq!(markdown.matches("## Shared (").count(), 2);
    assert!(markdown.contains("Personal fixture") && markdown.contains("Everywhere fixture"));
    assert!(!markdown.contains("Repository fixture") && !markdown.contains("Other repository fixture"));

    assert_eq!(store.export_all_markdown(&file).unwrap(), 4);
    let markdown = std::fs::read_to_string(&file).unwrap();
    for part in [
        "## Shared (",
        "## o/a (",
        "## o/b (",
        "Personal fixture",
        "Everywhere fixture",
        "Repository fixture",
        "Other repository fixture",
    ] {
        assert!(markdown.contains(part), "{part} in {markdown}");
    }
}

#[test]
fn a_hidden_note_in_a_local_repository_is_not_named_by_its_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let (a, _) = repo(tmp.path(), "a");
    let local = tmp.path().join("secret-client");
    std::fs::create_dir(&local).unwrap();
    git(&local, &["init", "-q"]);
    let hidden = store
        .remember(
            Repository::discover(&local).unwrap().scope(),
            Source::Person,
            "Elsewhere",
        )
        .unwrap();
    let session = session(&store, &a, "shared");
    for tool in ["recall", "edit"] {
        let answer = session
            .call(tool, &json!({"id": hidden.id, "text": "Changed"}))
            .unwrap_err();
        assert!(answer.contains("another repository on this computer"), "{answer}");
        assert!(!answer.contains("secret-client"), "{answer}");
    }
    assert_eq!(store.all_entries().unwrap().entries[0].text, "Elsewhere");
}

#[test]
fn forget_all_and_the_off_check_include_shared_notes() {
    let tmp = tempfile::tempdir().unwrap();
    let store = store(tmp.path());
    let agent = Source::Session {
        agent: "claude".into(),
        session: "s".into(),
    };
    store.remember(Scope::Shared, agent, "Shared").unwrap();
    assert!(!store.disable_if_empty().unwrap());
    store.forget_all().unwrap();
    assert!(store.all_entries().unwrap().entries.is_empty());
    assert!(store.disable_if_empty().unwrap());
}
