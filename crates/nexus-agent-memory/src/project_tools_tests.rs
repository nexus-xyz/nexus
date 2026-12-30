use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::project::ProjectNote;
use crate::tools::{AGENT_ENV, PROJECT_OFF, ROOT_ENV, SESSION_ENV, SHARING_ENV};
use crate::{Scope, Store};

fn note(id: &str, title: &str, body: &str) -> ProjectNote {
    ProjectNote {
        id: id.into(),
        revision: 1,
        title: title.into(),
        body: body.into(),
        tags: vec!["release".into()],
        created_at: String::new(),
        updated_at: String::new(),
        created_by: None,
        updated_by: None,
    }
}

/// A project cache synced to one note, with `access`.
fn project_cache(dir: &Path, access: Access) -> PathBuf {
    let path = ProjectCache::path(dir, "gateway|person|org", "prj_1");
    let mut cache = ProjectCache::open(&path).expect("open");
    let generation = cache.generation().expect("generation");
    cache.set_access(generation, access).expect("access");
    cache.observe_memory_generation(1).expect("generation 1");
    let notes = [note("p1", "Release steps", "Tag, then publish the notes.")];
    cache
        .apply_snapshot_then_changes(generation, &notes, &[], "c0")
        .expect("sync");
    path
}

fn session(store: &Store, cwd: &Path, project: Option<&Path>) -> Option<Session> {
    let env = |name: &str| match name {
        ROOT_ENV => Some(store.root().display().to_string()),
        AGENT_ENV => Some("codex".into()),
        SESSION_ENV => Some("s".into()),
        SHARING_ENV => Some("shared".into()),
        PROJECT_CACHE_ENV => project.map(|path| path.display().to_string()),
        PROJECT_NAME_ENV => Some("Atlas".into()),
        _ => None,
    };
    Session::from_mcp_env(cwd, &env)
}

fn pending(path: &Path) -> usize {
    ProjectCache::open(path).expect("open").pending().expect("pending")
}

/// The IDs a `recall` list names, sorted, with project notes marked `project:`.
fn ids(answer: &Value) -> Vec<String> {
    let mut ids: Vec<String> = answer
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| {
            let id = entry["id"].as_str().unwrap_or_default();
            if entry["scope"] == "project" {
                format!("project:{id}")
            } else {
                id.to_owned()
            }
        })
        .collect();
    ids.sort();
    ids
}

/// Spec row "An existing local or Assistant user upgrades": local notes stay where they are and as they are, the
/// tools still reach them, and nothing goes to the project.
#[test]
fn an_existing_local_user_keeps_notes_and_nothing_uploads() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let before = session(&store, tmp.path(), None).expect("local tools");
    let kept = before
        .call("remember", &json!({"text": "Use the staging key"}))
        .expect("save");
    let moved = before.call("remember", &json!({"text": "Old fact"})).expect("save");

    // The project turns project memory on: the same person's next session gets its cache too.
    let cache = project_cache(tmp.path(), Access::Write);
    let after = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let listed = after.call("recall", &json!({})).expect("recall");
    let mut expected: Vec<String> = [&kept, &moved]
        .iter()
        .map(|saved| saved["id"].as_str().unwrap_or_default().to_owned())
        .chain(["project:p1".to_owned()])
        .collect();
    expected.sort();
    assert_eq!(ids(&listed), expected);
    // Local notes are edited and forgotten where they are.
    after
        .call(
            "edit",
            &json!({"id": kept["id"], "text": "Use the staging key, not prod"}),
        )
        .expect("edit");
    after.call("forget", &json!({"id": moved["id"]})).expect("forget");
    let saved = after
        .call("remember", &json!({"text": "Local only", "scope": "shared"}))
        .expect("save locally");
    assert_eq!(saved["saved"], "Saved for all your projects.");
    let entries = store.entries_with_issues(None).expect("entries").entries;
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.scope == Scope::Shared));
    assert!(
        entries
            .iter()
            .any(|entry| entry.text == "Use the staging key, not prod")
    );
    assert_eq!(pending(&cache), 0, "no automatic upload");
}

#[test]
fn remember_saves_to_the_project_only_when_the_person_may_write_there() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let saved = tools
        .call(
            "remember",
            &json!({"text": "Deploys need a second reviewer", "name": "Deploy rule"}),
        )
        .expect("save");
    assert_eq!(saved["scope"], "project");
    assert!(saved["saved"].as_str().is_some_and(|text| text.contains("Atlas")));
    let read = tools.call("recall", &json!({"id": saved["id"]})).expect("read");
    assert_eq!(
        (read["name"].as_str(), read["state"].as_str()),
        (Some("Deploy rule"), Some("pending"))
    );
    assert_eq!(pending(&cache), 1);

    // Read-only: the default stays local, and an explicit project save is refused.
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    handle.set_access(generation, Access::Read).expect("read only");
    let saved = tools.call("remember", &json!({"text": "A local fact"})).expect("save");
    assert_eq!(saved["saved"], "Saved for all your projects.");
    let refused = tools
        .call("remember", &json!({"text": "x", "scope": "project"}))
        .expect_err("read only");
    assert!(refused.contains("can't change the project memory of Atlas"));

    // The app removed the cache (sign-out): the session has no project notes, and says so.
    ProjectCache::remove(&cache).expect("remove");
    assert!(
        !ids(&tools.call("recall", &json!({})).expect("recall"))
            .iter()
            .any(|id| id.starts_with("project:"))
    );
    let gone = tools
        .call("remember", &json!({"text": "x", "scope": "project"}))
        .expect_err("no cache");
    assert_eq!(gone, UNAVAILABLE);
}

#[test]
fn a_session_with_local_memory_off_still_has_project_memory() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    assert!(
        session(&store, tmp.path(), None).is_none(),
        "no tools without any memory"
    );
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("project tools");
    assert_eq!(ids(&tools.call("recall", &json!({})).expect("recall")), ["project:p1"]);
    let found = tools.call("recall", &json!({"query": "publish"})).expect("search");
    assert_eq!(
        (found["total"].as_u64(), found["notes"][0]["id"].as_str()),
        (Some(1), Some("p1"))
    );
    assert_eq!(
        tools.call("remember", &json!({"text": "fact"})).expect("save")["scope"],
        "project"
    );
    let off = tools
        .call("remember", &json!({"text": "fact", "scope": "shared"}))
        .expect_err("local memory is off");
    assert_eq!(
        off,
        "Shared memory is off on this computer. Turn it on from the Memory page."
    );
}

/// Build 370 note B: with local notes off and the project's memory off too, the answer gives each its own paragraph,
/// names the switch that turned local notes off, and no longer says the session keeps local notes. Local notes are read
/// at each call: a switch turned off after the session started counts.
#[test]
fn local_and_project_memory_both_off_answer_in_two_paragraphs() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    let cache = project_cache(tmp.path(), Access::Write);
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    handle.set_memory_off(generation).expect("off");
    let project_off = "Project memory is off for this project (Atlas), so this session reads and saves no notes. \
                       Its notes come back when the project turns memory on again.";

    // The person's switch was off when the session started.
    let tools = session(&store, tmp.path(), Some(&cache)).expect("project tools");
    let both = format!("Shared memory is off on this computer. Turn it on from the Memory page.\n\n{project_off}");
    assert_eq!(tools.call("recall", &json!({})).expect_err("nothing to read"), both);
    assert_eq!(
        tools
            .call("remember", &json!({"text": "fact"}))
            .expect_err("nothing to save to"),
        both
    );

    // The switch was off at the start, and is on now: still no local notes, and the answer says why.
    store.set_enabled(true).expect("on since");
    assert_eq!(
        tools.call("recall", &json!({})).expect_err("nothing to read"),
        format!(
            "Shared memory was off on this computer when this session started. A new session will have local notes.\n\n{project_off}"
        )
    );

    // The switch was on at the start, and turned off since.
    let started_on = session(&store, tmp.path(), Some(&cache)).expect("tools");
    store.set_enabled(false).expect("off since");
    assert_eq!(
        started_on.call("recall", &json!({})).expect_err("nothing to read"),
        both
    );

    // This project's choice turned local notes off, with the person's switch on.
    store.set_enabled(true).expect("on");
    let env = |name: &str| match name {
        ROOT_ENV => Some(store.root().display().to_string()),
        AGENT_ENV => Some("codex".into()),
        SESSION_ENV => Some("s3".into()),
        SHARING_ENV => Some("off".into()),
        PROJECT_CACHE_ENV => Some(cache.display().to_string()),
        PROJECT_NAME_ENV => Some("Atlas".into()),
        _ => None,
    };
    let chose_off = Session::from_mcp_env(tmp.path(), &env).expect("tools");
    assert_eq!(
        chose_off.call("recall", &json!({})).expect_err("nothing to read"),
        format!("{PROJECT_OFF}\n\n{project_off}")
    );

    // This project's choice is off, and the switch was off at launch too: once the switch is on, the project's choice
    // is what keeps local notes off, and a new session wouldn't have them either.
    store.set_enabled(false).expect("off");
    let both_off = Session::from_mcp_env(tmp.path(), &env).expect("tools");
    store.set_enabled(true).expect("on since");
    assert_eq!(
        both_off.call("recall", &json!({})).expect_err("nothing to read"),
        format!("{PROJECT_OFF}\n\n{project_off}")
    );

    // The switch turns off between the call's read of it and the store's own check: the store's refusal counts.
    let mid_call = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let switch = store.clone();
    crate::tools::AFTER_LOCAL_READ
        .with(|hook| *hook.borrow_mut() = Some(Box::new(move || switch.set_enabled(false).expect("off mid-call"))));
    let raced = mid_call.call("recall", &json!({}));
    crate::tools::AFTER_LOCAL_READ.with(|hook| hook.borrow_mut().take());
    assert_eq!(raced.expect_err("nothing to read"), both);
}

/// D100: a session started before the project's memory first synced has no project notes, and says so in each
/// answer rather than seem to have none.
#[test]
fn a_session_started_before_the_first_sync_says_project_memory_was_not_ready() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let env = |name: &str| match name {
        ROOT_ENV => Some(store.root().display().to_string()),
        AGENT_ENV => Some("codex".into()),
        SESSION_ENV => Some("s".into()),
        SHARING_ENV => Some("shared".into()),
        PROJECT_PENDING_ENV => Some("Atlas".into()),
        _ => None,
    };
    let tools = Session::from_mcp_env(tmp.path(), &env).expect("tools");
    let saved = tools.call("remember", &json!({"text": "A fact"})).expect("saved here");
    assert_ne!(saved["scope"], "project");
    let not_ready = saved["projectMemory"].as_str().expect("says why").to_owned();
    assert!(not_ready.contains("Atlas") && not_ready.contains("new session"));
    let refused = tools
        .call("remember", &json!({"text": "A fact", "scope": "project"}))
        .expect_err("no project notes");
    assert_eq!(refused, not_ready);
    let listed = tools.call("recall", &json!({})).expect("recall");
    let last = listed.as_array().and_then(|list| list.last()).expect("an entry");
    assert_eq!(last["message"], not_ready.as_str());
}

/// D155: while a sign-out's cleanup is unfinished, project memory is paused, and each answer says why: a running
/// session's, and one launched while paused.
#[test]
fn a_paused_project_memory_says_why_in_each_answer() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    assert!(
        tools.call("recall", &json!({"id": "p1"})).is_ok(),
        "on before the sign-out"
    );
    std::fs::write(ProjectCache::sign_out_mark(tmp.path()), b"").expect("mark");
    let refused = tools
        .call("remember", &json!({"text": "A fact", "scope": "project"}))
        .expect_err("no project notes");
    assert_eq!(refused, PAUSED);
    let saved = tools.call("remember", &json!({"text": "A fact"})).expect("saved here");
    assert_eq!(saved["projectMemory"], PAUSED);
    let listed = tools.call("recall", &json!({})).expect("recall");
    assert!(
        !ids(&listed).contains(&"project:p1".to_string()),
        "no project note shows"
    );

    // A session launched while paused says the same.
    let env = |name: &str| match name {
        ROOT_ENV => Some(store.root().display().to_string()),
        AGENT_ENV => Some("codex".into()),
        SESSION_ENV => Some("s2".into()),
        SHARING_ENV => Some("shared".into()),
        PROJECT_PENDING_ENV => Some("Atlas".into()),
        PROJECT_PAUSED_ENV => Some("1".into()),
        _ => None,
    };
    let launched = Session::from_mcp_env(tmp.path(), &env).expect("tools");
    let saved = launched
        .call("remember", &json!({"text": "Another"}))
        .expect("saved here");
    assert_eq!(saved["projectMemory"], PAUSED);
}

/// D140: a session keeps its tools while the project's memory is off. Each answer says it is off, nothing reaches
/// the project's notes, and they come back when it is on again.
#[test]
fn a_session_says_project_memory_is_off_and_works_again_once_it_is_on() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    handle.set_memory_off(generation).expect("off");

    let saved = tools.call("remember", &json!({"text": "A fact"})).expect("saved here");
    assert_ne!(saved["scope"], "project");
    let off = saved["projectMemory"].as_str().expect("says why").to_owned();
    assert!(off.starts_with("Project memory is off for this project (Atlas)"));
    let refused = tools
        .call("remember", &json!({"text": "A fact", "scope": "project"}))
        .expect_err("no project notes");
    assert_eq!(refused, off);
    let listed = tools.call("recall", &json!({})).expect("recall");
    assert!(!ids(&listed).contains(&"project:p1".to_owned()));
    assert_eq!(
        listed.as_array().and_then(|list| list.last()).expect("an entry")["message"],
        off.as_str()
    );
    assert_eq!(pending(&cache), 0);

    handle.set_access(generation, Access::Write).expect("on again");
    let listed = tools.call("recall", &json!({})).expect("recall");
    assert!(ids(&listed).contains(&"project:p1".to_owned()));
    let saved = tools
        .call("remember", &json!({"text": "Back", "scope": "project"}))
        .expect("saved to the project");
    assert_eq!(
        (saved["scope"].as_str(), saved.get("projectMemory")),
        (Some("project"), None)
    );
}

/// Turn the cache's memory off, or on again with write access, as a sync pass does.
fn toggle(cache: &Path, off: bool) -> Box<dyn FnOnce()> {
    let cache = cache.to_owned();
    Box::new(move || {
        let mut handle = ProjectCache::open(&cache).expect("open");
        let generation = handle.generation().expect("generation");
        if off {
            handle.set_memory_off(generation).expect("off");
        } else {
            handle.set_access(generation, Access::Write).expect("on");
        }
    })
}

/// #2062 item 4: memory toggles while a call runs. The answer's off notice follows what the operation's own
/// transaction read, not the state after it: a save made while on says nothing of off, and a recall that found its
/// notes hidden by off says so even when memory is on again before it answers.
#[test]
fn a_toggle_during_a_call_never_makes_its_answer_disagree_with_what_it_did() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let steps = |first: Box<dyn FnOnce()>, second: Box<dyn FnOnce()>| {
        crate::tools::BETWEEN_STEPS.with(|steps| steps.borrow_mut().extend([first, second]));
    };

    // On for the save; off before the answer.
    steps(Box::new(|| {}), toggle(&cache, true));
    let saved = tools
        .call("remember", &json!({"text": "A fact", "scope": "project"}))
        .expect("saved to the project");
    assert_eq!(
        (saved["scope"].as_str(), saved.get("projectMemory")),
        (Some("project"), None)
    );
    assert_eq!(pending(&cache), 1);

    // On for the notice read; off for the recall; on again before the answer.
    toggle(&cache, false)();
    steps(toggle(&cache, true), toggle(&cache, false));
    let listed = tools.call("recall", &json!({})).expect("recall");
    assert!(!ids(&listed).contains(&"project:p1".to_owned()));
    let last = listed.as_array().and_then(|list| list.last()).expect("an entry");
    assert!(
        last["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("Project memory is off for this project (Atlas)")),
        "{listed}"
    );

    // Off between the notice read and the save: the refusal is the off notice, once.
    steps(toggle(&cache, true), Box::new(|| {}));
    let refused = tools
        .call("remember", &json!({"text": "Another", "scope": "project"}))
        .expect_err("refused while off");
    assert!(
        refused.starts_with("Project memory is off for this project (Atlas)"),
        "{refused}"
    );
    assert_eq!(refused.matches("Project memory is off").count(), 1, "{refused}");

    // Judge #2274 r1 item 1: a default-scope save routed to the local notes because memory was off, and memory on
    // again before the answer: the answer still says why it stayed local.
    toggle(&cache, false)();
    steps(toggle(&cache, true), toggle(&cache, false));
    let saved = tools
        .call("remember", &json!({"text": "Routed here"}))
        .expect("saved here");
    assert_ne!(saved["scope"], "project");
    assert!(
        saved["projectMemory"]
            .as_str()
            .is_some_and(|notice| notice.starts_with("Project memory is off for this project (Atlas)")),
        "{saved}"
    );

    // The same for an unversioned forget of a project note that off hid: it goes to the local notes, and says why.
    steps(toggle(&cache, true), toggle(&cache, false));
    let answer = match tools.call("forget", &json!({"id": "p1"})) {
        Ok(answer) => answer.to_string(),
        Err(error) => error,
    };
    assert!(
        answer.contains("Project memory is off for this project (Atlas)"),
        "{answer}"
    );
}

/// Judge #2274 r1 item 2: project memory turns off during a call while local notes are off too. The answer the
/// operation's own transaction decides never promises local notes: not a recall's success, nor a save's refusal.
#[test]
fn a_toggle_during_a_call_with_local_notes_off_promises_no_local_notes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let project_off = "Project memory is off for this project (Atlas), so this session reads and saves no notes. \
                       Its notes come back when the project turns memory on again.";
    let steps = |first: Box<dyn FnOnce()>, second: Box<dyn FnOnce()>| {
        crate::tools::BETWEEN_STEPS.with(|steps| steps.borrow_mut().extend([first, second]));
    };

    // This project's choice turned local notes off: the recall succeeds with no local notes.
    let env = |name: &str| match name {
        ROOT_ENV => Some(store.root().display().to_string()),
        AGENT_ENV => Some("codex".into()),
        SESSION_ENV => Some("s4".into()),
        SHARING_ENV => Some("off".into()),
        PROJECT_CACHE_ENV => Some(cache.display().to_string()),
        PROJECT_NAME_ENV => Some("Atlas".into()),
        _ => None,
    };
    let chose_off = Session::from_mcp_env(tmp.path(), &env).expect("tools");
    steps(toggle(&cache, true), toggle(&cache, false));
    let listed = chose_off.call("recall", &json!({})).expect("recall");
    let last = listed.as_array().and_then(|list| list.last()).expect("an entry");
    assert_eq!(last["message"], project_off, "{listed}");

    // The person's switch is off: a project save refused by off says so once, with no local notes promised.
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    store.set_enabled(false).expect("off");
    steps(toggle(&cache, true), toggle(&cache, false));
    let refused = tools
        .call("remember", &json!({"text": "A fact", "scope": "project"}))
        .expect_err("refused while off");
    assert_eq!(refused, project_off);
}

/// The Memory page waits for an edit in review before it deletes (`ProjectCache::delete_confirmed`); an agent's forget
/// doesn't: it still answers, on the version it recalled.
#[test]
fn forget_still_answers_while_an_edit_of_the_note_is_in_review() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let first = tools.call("recall", &json!({"id": "p1"})).expect("read");
    tools
        .call(
            "edit",
            &json!({"id": "p1", "text": "Mine.", "version": first["version"]}),
        )
        .expect("edit");
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    for op in handle.claim_next().expect("claim") {
        let changed = crate::project::Outcome::Conflict {
            revision: Some(2),
            deleted: false,
        };
        handle.settle(generation, &op.op_id, changed).expect("settle");
    }
    assert_eq!(handle.review().expect("review").len(), 1, "the edit waits for review");
    let shown = handle.note("p1").expect("read").expect("shown").seen;
    let refused = handle.delete_confirmed("p1", &shown).expect_err("the page waits");
    assert_eq!(refused.to_string(), crate::project::IN_REVIEW);
    drop(handle);
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    let forgot = tools
        .call("forget", &json!({"id": "p1", "version": read["version"]}))
        .expect("forget answers, not a tool error");
    assert!(forgot["deleted"].is_boolean(), "{forgot}");
}

#[test]
fn edit_and_forget_act_on_the_project_note_they_name() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    // D90: without the version recall gave, a project note is left as it is.
    for (tool, args) in [
        ("edit", json!({"id": "p1", "text": "x"})),
        ("forget", json!({"id": "p1"})),
    ] {
        let refused = tools.call(tool, &args).expect("answer");
        assert_eq!(refused["message"], NEEDS_VERSION);
    }
    assert_eq!(pending(&cache), 0);

    let first = tools.call("recall", &json!({"id": "p1"})).expect("read");
    let edited = tools
        .call(
            "edit",
            &json!({"id": "p1", "text": "Tag, publish, then announce.", "version": first["version"]}),
        )
        .expect("edit");
    assert_eq!(
        (edited["scope"].as_str(), edited["edited"].as_bool()),
        (Some("project"), Some(true))
    );
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    assert_eq!(
        (read["text"].as_str(), read["name"].as_str(), read["state"].as_str()),
        (
            Some("Tag, publish, then announce."),
            Some("Release steps"),
            Some("pending")
        )
    );
    // A forget on what the first recall showed, before the edit, is held for review: the note stays.
    let held = tools
        .call("forget", &json!({"id": "p1", "version": first["version"]}))
        .expect("forget");
    assert_eq!(
        (held["deleted"].as_bool(), held["outcome"].as_str()),
        (Some(false), Some("review"))
    );
    assert!(
        tools.call("recall", &json!({"id": "p1"})).is_ok(),
        "the note stays visible"
    );
    // On what the latest recall showed, it is queued and hides the note.
    let queued = tools
        .call("forget", &json!({"id": "p1", "version": read["version"]}))
        .expect("forget");
    assert_eq!(
        (queued["deleted"].as_bool(), queued["outcome"].as_str()),
        (Some(true), Some("queued"))
    );
    assert!(
        tools.call("recall", &json!({"id": "p1"})).is_err(),
        "a queued delete hides the note"
    );
    assert_eq!(pending(&cache), 1, "the delete took the unsent edit's place");
}

/// Judge item 2: a versioned call in a session with no project never touches a local note with the same ID.
#[test]
fn a_versioned_call_without_a_project_changes_no_local_note() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let tools = session(&store, tmp.path(), None).expect("local tools");
    let saved = tools.call("remember", &json!({"text": "Local"})).expect("save");
    for (tool, args) in [
        ("edit", json!({"id": saved["id"], "text": "x", "version": "1.1."})),
        ("forget", json!({"id": saved["id"], "version": "1.1."})),
    ] {
        assert_eq!(tools.call(tool, &args).expect_err("refused"), NO_PROJECT_FOR_VERSION);
    }
    let entries = store.entries_with_issues(None).expect("entries").entries;
    assert_eq!(
        entries.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>(),
        ["Local"]
    );
}

/// Judge item 4: a bounded call's revoked write admission leaves the project outbox as it was.
#[test]
fn revoked_write_admission_leaves_the_project_outbox_unchanged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let generation = store.enable_generation().expect("generation").expect("enabled");
    let cache = project_cache(tmp.path(), Access::Write);
    let mut tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    tools.store = store.clone().for_enable_generation(generation);
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    let revoked = || Err(io::Error::new(io::ErrorKind::PermissionDenied, "revoked"));
    let budget = std::time::Duration::from_secs(5);
    for (tool, args) in [
        ("remember", json!({"text": "A project fact"})),
        ("edit", json!({"id": "p1", "text": "x", "version": read["version"]})),
        ("forget", json!({"id": "p1", "version": read["version"]})),
    ] {
        assert!(tools.call_bounded(tool, &args, budget, revoked).is_err(), "{tool}");
    }
    assert_eq!(pending(&cache), 0);
    assert!(
        ProjectCache::open(&cache)
            .expect("open")
            .review()
            .expect("review")
            .is_empty()
    );
}

/// A bounded call waits for the cache's write lock only as long as its budget, not SQLite's own five seconds.
#[test]
fn a_project_write_waits_for_the_lock_only_within_its_budget() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let generation = store.enable_generation().expect("generation").expect("enabled");
    let cache = project_cache(tmp.path(), Access::Write);
    let mut tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    tools.store = store.clone().for_enable_generation(generation);
    // The app holds the write lock.
    let app = rusqlite::Connection::open(&cache).expect("app");
    app.execute_batch("begin immediate").expect("lock");
    let started = std::time::Instant::now();
    let budget = std::time::Duration::from_millis(300);
    let saved = tools.call_bounded("remember", &json!({"text": "A project fact"}), budget, || Ok(()));
    assert!(saved.is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    app.execute_batch("rollback").expect("unlock");
    assert_eq!(pending(&cache), 0);
}

/// A version names one note of one cache: another note's token changes nothing.
#[test]
fn a_version_from_another_note_changes_nothing() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    let cache = project_cache(tmp.path(), Access::Write);
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    let other = crate::project::Change::Upsert {
        note: Box::new(note("p2", "Rollback steps", "Revert, then publish.")),
    };
    handle.apply_changes(generation, "c0", &[other], "c1").expect("feed");
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    for (tool, args) in [
        ("edit", json!({"id": "p2", "text": "x", "version": read["version"]})),
        ("forget", json!({"id": "p2", "version": read["version"]})),
    ] {
        assert_eq!(tools.call(tool, &args).expect_err(tool), BAD_VERSION);
    }
    assert_eq!(pending(&cache), 0);
}

/// Judge item 5: recall checks its arguments once, whichever notes it reads.
#[test]
fn recall_checks_its_arguments_before_reading_project_notes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("project tools");
    assert!(tools.call("recall", &json!({"id": "p1", "query": "publish"})).is_err());
    assert!(tools.call("recall", &json!({"query": "   "})).is_err());
}

#[test]
fn an_edit_based_on_an_earlier_recall_never_overwrites_a_later_change() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    // Someone else edits the note before the agent writes.
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    let mut theirs = note("p1", "Release steps", "Theirs.");
    theirs.revision = 2;
    let change = crate::project::Change::Upsert { note: Box::new(theirs) };
    handle.apply_changes(generation, "c0", &[change], "c1").expect("feed");
    let edited = tools
        .call(
            "edit",
            &json!({"id": "p1", "text": "Mine.", "version": read["version"]}),
        )
        .expect("edit");
    assert_eq!(edited["scope"], "project");
    // It goes on the revision the recall showed, so Gateway refuses it (412) and the draft waits for review.
    let sent = handle.claim_next().expect("claim");
    assert_eq!(sent[0].base_revision, Some(1));
    // Editing again on the same, now stale, recall: the queued edit stands and this one waits for review.
    let late = tools
        .call(
            "edit",
            &json!({"id": "p1", "text": "Mine, again.", "version": read["version"]}),
        )
        .expect("edit");
    assert_eq!(late["edited"], false);
    let bad = tools
        .call("edit", &json!({"id": "p1", "text": "x", "version": "nonsense"}))
        .expect_err("bad version");
    assert_eq!(bad, BAD_VERSION);
}

/// D87: an edit or forget with a version names a project note, so it never falls through to the local notes, even
/// when the note was deleted since the recall.
#[test]
fn an_edit_on_a_project_note_deleted_since_recall_keeps_the_text_for_review() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).expect("enable");
    let cache = project_cache(tmp.path(), Access::Write);
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    let local = tools
        .call("remember", &json!({"text": "A local fact", "scope": "shared"}))
        .expect("save locally");
    let read = tools.call("recall", &json!({"id": "p1"})).expect("read");
    // Someone deletes the note elsewhere.
    let mut handle = ProjectCache::open(&cache).expect("open");
    let generation = handle.generation().expect("generation");
    let gone = crate::project::Change::Delete {
        tombstone: crate::project::Tombstone {
            id: "p1".into(),
            revision: 2,
        },
    };
    handle.apply_changes(generation, "c0", &[gone], "c1").expect("feed");

    let edited = tools
        .call(
            "edit",
            &json!({"id": "p1", "text": "Tag, then publish.", "version": read["version"]}),
        )
        .expect("edit");
    assert_eq!(
        (edited["edited"].as_bool(), edited["scope"].as_str()),
        (Some(false), Some("project"))
    );
    assert!(
        edited["review"]
            .as_str()
            .is_some_and(|text| text.contains("deleted elsewhere"))
    );
    let review = handle.review().expect("review");
    assert_eq!(
        review[0].draft.as_ref().map(|draft| draft.body.as_str()),
        Some("Tag, then publish.")
    );
    let forgot = tools
        .call("forget", &json!({"id": "p1", "version": read["version"]}))
        .expect("forget");
    assert_eq!(forgot["deleted"], false);
    // No local note was touched.
    let entries = store.entries_with_issues(None).expect("entries").entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(Some(entries[0].id.to_string()), local["id"].as_str().map(str::to_owned));
    assert_eq!(entries[0].text, "A local fact");
}

#[test]
fn a_session_never_reaches_the_cache_of_a_later_sign_in() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let store = Store::new(tmp.path().join("memory"));
    let cache = project_cache(tmp.path(), Access::Write);
    // The session binds at launch, before it ever opens its project's notes.
    let tools = session(&store, tmp.path(), Some(&cache)).expect("tools");
    // Sign-out removes the cache; a new sign-in makes one at the same path.
    ProjectCache::remove_account(tmp.path(), "gateway|person|org").expect("sign out");
    let unbound = session(&store, tmp.path(), Some(&cache)).expect("a session started with no cache");
    project_cache(tmp.path(), Access::Write);
    for old in [&tools, &unbound] {
        assert!(
            ids(&old.call("recall", &json!({})).expect("recall")).is_empty(),
            "an old session sees nothing of the new cache"
        );
        let refused = old
            .call("remember", &json!({"text": "x", "scope": "project"}))
            .expect_err("not this session's cache");
        assert_eq!(refused, UNAVAILABLE);
    }
    assert_eq!(pending(&cache), 0);
    let fresh = session(&store, tmp.path(), Some(&cache)).expect("a new session");
    assert_eq!(ids(&fresh.call("recall", &json!({})).expect("recall")), ["project:p1"]);
}
