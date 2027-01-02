use super::*;
use crate::event::ThreadSummary;
use crate::store::{Store, ThreadRecord};

pub(super) fn terminal_test_store(scope: &str, mode: &str, threads: &[&str]) -> Store {
    let store = Store::in_memory().expect("fixture store");
    add_terminal_test_threads(&store, scope, mode, threads);
    store
}

fn add_terminal_test_threads(store: &Store, scope: &str, mode: &str, threads: &[&str]) {
    let project = store.add_project(&std::env::temp_dir(), 100).expect("fixture project");
    for thread in threads {
        let summary: ThreadSummary = serde_json::from_value(json!({
            "id":thread, "projectId":project.id, "title":"Terminal fixture", "agent":"claude",
            "model":null, "permissionMode":mode, "via":"nexus", "status":"idle", "costUsd":0.,
            "nexusSessions":[], "createdAt":100, "updatedAt":100, "archived":false
        }))
        .expect("fixture thread summary");
        store
            .insert_thread(&ThreadRecord {
                summary,
                native_id: "native".into(),
                native_started: false,
                scope: scope.into(),
                fork_from: None,
                seed: None,
                automatic_title: false,
                delivered_seq: 0,
                halt: None,
            })
            .expect("fixture thread");
    }
}

pub(super) fn test_terminals(scope: &str, threads: &[&str]) -> Terminals {
    let store = terminal_test_store(scope, "default", threads);
    let terminals = Terminals::with_store(Arc::new(Mutex::new(store))).expect("terminal fixture");
    terminals.context(scope, None);
    terminals
}

#[test]
fn a_late_terminal_exit_cannot_reopen_a_recovered_watch() {
    let root = tempfile::tempdir().expect("fixture folder");
    let path = root.path().join("workbench.sqlite3");
    let open = || Store::open(&path).expect("fixture store");
    let owner = crate::owner::StoreOwner::take(root.path()).expect("first owner");
    let store = open();
    add_terminal_test_threads(&store, "scope", "auto", &["thread"]);
    let old = Terminals::with_store(Arc::new(Mutex::new(store))).expect("first terminals");
    old.context("scope", None);
    let entry = old
        .stage(
            "scope",
            "thread",
            root.path().to_path_buf(),
            &json!({"command":"echo hello","request_id":"one"}),
        )
        .expect("stage terminal");
    {
        let mut state = entry.state();
        state.info.status = "running".into();
        state.info.watched = true;
        state.watch.requested = true;
        entry.persist(&state, "running").expect("record running command");
    }

    // Keep the execution alive as the exit worker does after clear sends Stop.
    old.clear();
    drop(owner);
    let owner = crate::owner::StoreOwner::take(root.path()).expect("replacement owner");
    let reopened = Terminals::with_store(Arc::new(Mutex::new(open()))).expect("recover command");
    assert_eq!(reopened.take_restarted("scope").len(), 1);

    {
        let mut state = entry.state();
        state.info.status = "interrupted".into();
        state.info.exit_code = Some(0);
        state.info.ended_at = Some(crate::now_ms());
        entry.persist_result(&state, "ended");
    }

    reopened.context("scope", None);
    let recovered = reopened
        .find("scope", "thread", &entry.info().id)
        .expect("recovered entry");
    {
        let mut state = recovered.state();
        assert_eq!(
            state.info.exit_code, None,
            "the old worker changed the recovered command"
        );
        state.info.name = "Reviewed command".into();
        recovered.persist(&state, "rename").expect("edit recovered command");
    }
    drop(owner);
    let _owner = crate::owner::StoreOwner::take(root.path()).expect("next owner");
    let again = Terminals::with_store(Arc::new(Mutex::new(open()))).expect("second recovery");
    assert!(
        again.take_restarted("scope").is_empty(),
        "the late exit caused a second restart notice"
    );
}

#[test]
fn bounded_output_reports_the_gap_and_preserves_byte_cursors() {
    let mut output = Output::default();
    output.push(&vec![b'x'; OUTPUT_LIMIT + 42]);
    let (bytes, next, truncated) = output.read(0, 17);
    assert_eq!(bytes, vec![b'x'; 17]);
    assert_eq!(next, 59);
    assert!(truncated);
    assert_eq!(output.bytes.len(), OUTPUT_LIMIT);
    let (_, next, truncated) = output.read(next, 12);
    assert_eq!(next, 71);
    assert!(!truncated);
}

#[test]
fn control_bytes_are_valid_input_and_commands_reject_nul() {
    assert_eq!(
        text(&json!({"data":"\r"}), "data", 5).expect("control byte input"),
        "\r"
    );
    assert_eq!(
        text(&json!({"data":"\u{3}"}), "data", 5).expect("control byte input"),
        "\u{3}"
    );
    assert!(text(&json!({"command":"echo\u{0}bad"}), "command", 50).is_err());
}

#[test]
fn terminal_ownership_and_account_boundaries_are_enforced() {
    let terminals = test_terminals("org", &["thread"]);
    terminals.context("org", Some("person-a".into()));
    let args = json!({"command":"echo hello","request_id":"one"});
    let entry = terminals
        .stage("org", "thread", PathBuf::from("/unused"), &args)
        .expect("stage fixture execution");
    assert!(terminals.find("other-org", "thread", &entry.info().id).is_err());
    assert!(terminals.find("org", "other-thread", &entry.info().id).is_err());
    assert_eq!(
        terminals
            .stage("org", "thread", PathBuf::from("/unused"), &args)
            .expect("stage fixture execution")
            .info()
            .id,
        entry.info().id
    );
    let conflict = terminals
        .stage(
            "org",
            "thread",
            PathBuf::from("/unused"),
            &json!({"command":"echo different","request_id":"one"}),
        )
        .err()
        .expect("refuse a different command with the same request ID");
    assert!(conflict.starts_with("terminal_request_conflict:"));
    terminals.context("org", Some("person-b".into()));
    assert!(terminals.find("org", "thread", &entry.info().id).is_err());
    assert_eq!(entry.info().status, "cancelled");
}

/// A command of the organization the person switched away from, with its sign-in kept for its runs.
fn command_left_behind() -> (Terminals, Arc<Execution>) {
    let terminals = test_terminals("org-a", &["thread"]);
    terminals.context("org-a", Some("ada-a".into()));
    let args = json!({"command":"echo hello","request_id":"one"});
    let entry = terminals
        .stage("org-a", "thread", PathBuf::from("/unused"), &args)
        .expect("stage fixture execution");
    terminals.context_with("org-b", Some("ada-b".into()), vec![("org-a".into(), "ada-a".into())]);
    (terminals, entry)
}

#[test]
fn a_command_goes_on_when_the_same_person_switches_organization() {
    let (terminals, entry) = command_left_behind();
    let found = terminals
        .find("org-a", "thread", &entry.info().id)
        .expect("its session still reaches it");
    assert!(Arc::ptr_eq(&found, &entry));
    assert_ne!(entry.info().status, "cancelled");
}

#[test]
fn a_run_of_the_organization_left_starts_commands_on_its_own_sign_in() {
    let (terminals, _) = command_left_behind();
    let args = json!({"command":"echo again","request_id":"two"});
    let entry = terminals
        .stage("org-a", "thread", PathBuf::from("/unused"), &args)
        .expect("stage in the organization left");
    assert_eq!(entry.identity.as_deref(), Some("ada-a"));
}

#[test]
fn a_command_of_the_organization_left_stops_when_its_sign_in_goes() {
    let (terminals, entry) = command_left_behind();
    terminals.context_with("org-b", Some("bea-b".into()), Vec::new());
    assert!(terminals.find("org-a", "thread", &entry.info().id).is_err());
    assert_eq!(entry.info().status, "cancelled");
}

#[test]
fn a_marked_command_carries_the_commit_trailer_hook_and_never_the_apps_secrets() {
    use nexus_client::commit_trailer::{Surface, VARIABLE, parameters};
    let app = || {
        [("PATH", "/bin"), ("NEXUS_MCP_TOKEN", "secret"), ("TAURI_X", "1")].map(|(k, v)| (k.to_string(), v.to_string()))
    };
    let plain = process::environment(app(), false, false);
    assert!(!plain.contains_key(VARIABLE));
    assert!(!plain.contains_key("NEXUS_MCP_TOKEN") && !plain.contains_key("TAURI_X"));
    assert_eq!(plain["PATH"], "/bin");
    let marked = process::environment(app(), true, false);
    assert_eq!(marked[VARIABLE], parameters(None, Surface::Desktop));
    assert!(!marked.contains_key("NEXUS_MCP_TOKEN"));
    // A desktop started from a Nexus session keeps that session's hook.
    let outer = parameters(None, Surface::Cli);
    let nested = process::environment([(VARIABLE.to_string(), outer.clone())], true, false);
    assert_eq!(nested[VARIABLE], outer);
}

/// A command gets only the variables a shell needs, never one it was not told about, whatever its name.
#[test]
fn a_command_gets_only_the_allowed_variables() {
    let app = [
        ("PATH", "/bin"),
        ("HOME", "/home/me"),
        ("LC_ALL", "C.UTF-8"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("SSH_AUTH_SOCK", "/tmp/agent"),
        ("WAYLAND_DISPLAY", "wayland-0"),
        ("NEXUS_API_KEY", "nx_secret"),
        ("ANTHROPIC_API_KEY", "sk_secret"),
        ("GITHUB_TOKEN", "gh_secret"),
        ("AWS_SECRET_ACCESS_KEY", "aws_secret"),
        ("LD_PRELOAD", "/tmp/evil.so"),
        ("NEXUS_MCP_TOKEN", "mcp_secret"),
        ("NEXUS_SOMETHING_NEW", "x"),
        ("HTTPS_PROXY", "http://proxy:3128"),
        ("no_proxy", "localhost"),
        ("XAUTHORITY", "/run/user/1000/xauth"),
        ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
        ("KDE_SESSION_VERSION", "6"),
        ("KDE_FULL_SESSION", "true"),
        ("DESKTOP_SESSION", "plasma"),
        ("KDE_SESSION_UID", "1000"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()));
    let env = process::environment(app, false, false);
    let mut keys: Vec<_> = env.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "COLORTERM",
            "DBUS_SESSION_BUS_ADDRESS",
            "DESKTOP_SESSION",
            "HOME",
            "HTTPS_PROXY",
            "KDE_FULL_SESSION",
            "KDE_SESSION_VERSION",
            "LC_ALL",
            "PATH",
            "SSH_AUTH_SOCK",
            "TERM",
            "WAYLAND_DISPLAY",
            "XAUTHORITY",
            "XDG_RUNTIME_DIR",
            "no_proxy"
        ]
    );
    assert!(env.values().all(|value| !value.contains("secret")), "{env:?}");
}

#[test]
fn terminal_session_id_replaces_the_apps_value_after_filtering() {
    let app = || {
        [("NEXUS_SESSION_ID", "t_outer"), ("NEXUS_API_KEY", "secret")].map(|(key, value)| (key.into(), value.into()))
    };
    let filtered = process::environment(app(), false, false);
    assert!(!filtered.contains_key("NEXUS_SESSION_ID"));

    let env = process::session_environment(app(), false, false, "t_current", None);
    assert_eq!(env["NEXUS_SESSION_ID"], "t_current");
    assert!(!env.contains_key("NEXUS_API_KEY"));
}

/// Only a command the agent wrote gets the run's send token. The person's own command, and the app's full grant
/// token, never do.
#[test]
fn only_an_agents_command_gets_the_send_token() {
    use crate::orchestra::{SEND_TOKEN_VAR, TOKEN_VAR};
    let app = || [(TOKEN_VAR, "full-grant"), (SEND_TOKEN_VAR, "outer")].map(|(key, value)| (key.into(), value.into()));
    let agent = process::session_environment(app(), false, true, "t_current", Some("send"));
    assert_eq!(agent[SEND_TOKEN_VAR], "send");
    assert!(!agent.contains_key(TOKEN_VAR));
    let person = process::session_environment(app(), false, false, "t_current", Some("send"));
    assert!(!person.contains_key(SEND_TOKEN_VAR) && !person.contains_key(TOKEN_VAR));
    let no_run = process::session_environment(app(), false, true, "t_current", None);
    assert!(!no_run.contains_key(SEND_TOKEN_VAR));
}

/// A terminal command (`keep_running` included) never carries a run's mark, even when the app itself was started
/// inside an agent run: no harness's stop or sweep reaches it (`run_mark`).
#[test]
fn a_terminal_command_never_carries_a_runs_mark() {
    let app = [(crate::run_mark::RUN_VAR.to_string(), "outer.run".to_string())];
    let env = process::session_environment(app, true, true, "t_current", None);
    assert!(!env.contains_key(crate::run_mark::RUN_VAR), "{env:?}");
}

/// A pasted script far over the old 32000-byte cap stages. One over the system's argument limit is refused with a
/// way to run it. Windows keeps 32000, under its command line.
#[cfg(unix)]
#[test]
fn a_long_command_stages_and_one_over_the_argument_limit_says_how_to_run_it() {
    let terminals = test_terminals("", &["thread"]);
    let cwd = PathBuf::from("/unused");
    let long = format!(
        "cat > notes.txt <<'EOF'\n{}\nEOF",
        "a line of the spec\n".repeat(MAX_COMMAND / 40)
    );
    assert!(long.len() > 32_000 && long.len() <= MAX_COMMAND);
    let entry = terminals
        .stage("", "thread", cwd.clone(), &json!({"command":long,"request_id":"long"}))
        .expect("a long command stages");
    assert_eq!(entry.info().command, long);
    entry.stop();

    let over = "a".repeat(MAX_COMMAND + 1);
    let error = terminals
        .stage("", "thread", cwd, &json!({"command":over,"request_id":"over"}))
        .err()
        .expect("over the argument limit");
    assert!(error.contains("Write a longer script to a file"), "{error}");
}

#[test]
fn an_evicted_execution_is_not_run_again_on_retry() {
    let terminals = test_terminals("", &["thread"]);
    let cwd = PathBuf::from("/unused");
    let args = json!({"command":"echo once","request_id":"one"});
    let entry = terminals
        .stage("", "thread", cwd.clone(), &args)
        .expect("stage original");
    let id = entry.info().id;
    {
        let mut state = entry.state();
        state.info.status = "completed".into();
        state.info.exit_code = Some(0);
        entry.persist(&state, "exited").expect("record completion");
    }

    for i in 0..MAX_PER_THREAD {
        let args = json!({"command":"echo later","request_id":format!("later-{i}")});
        terminals
            .stage("", "thread", cwd.clone(), &args)
            .expect("stage later command")
            .stop();
    }
    let retry = terminals
        .stage("", "thread", cwd, &args)
        .expect("restore the evicted receipt");
    let info = retry.info();
    assert!(info.restored);
    assert_eq!(info.id, id);
    assert_eq!(info.command, "echo once");
    assert_eq!(info.status, "completed");
    assert_eq!(info.exit_code, Some(0));
}

#[test]
fn live_commands_across_sessions_are_never_refused_for_the_registry_size() {
    let threads: Vec<String> = (0..5).map(|i| format!("thread-{i}")).collect();
    let names: Vec<&str> = threads.iter().map(String::as_str).collect();
    let terminals = test_terminals("", &names);
    let cwd = PathBuf::from("/unused");
    // 5 x 60 = 300 live commands: more than the 256 records the registry keeps in memory.
    for thread in &names {
        for i in 0..60 {
            let args = json!({"command":"sleep 1","request_id":format!("{thread}-{i}")});
            terminals
                .stage("", thread, cwd.clone(), &args)
                .unwrap_or_else(|e| panic!("stage {thread} #{i}: {e}"));
        }
    }
}

#[test]
fn one_session_runs_past_the_old_cap_and_only_a_runaway_is_refused() {
    let terminals = test_terminals("", &["thread"]);
    let cwd = PathBuf::from("/unused");
    for i in 0..MAX_LIVE_PER_THREAD {
        let args = json!({"command":"sleep 1","request_id":format!("live-{i}")});
        terminals
            .stage("", "thread", cwd.clone(), &args)
            .unwrap_or_else(|e| panic!("stage #{i}: {e}"));
    }
    let args = json!({"command":"sleep 1","request_id":"one-too-many"});
    let error = terminals
        .stage("", "thread", cwd.clone(), &args)
        .err()
        .expect("a runaway session is refused");
    assert!(error.starts_with("terminal_limit:"), "{error}");
    assert!(error.contains("terminal_stop"), "{error}");

    // Stopping one frees a place.
    let first = json!({"command":"sleep 1","request_id":"live-0"});
    terminals
        .stage("", "thread", cwd.clone(), &first)
        .expect("same receipt")
        .stop();
    terminals
        .stage("", "thread", cwd, &args)
        .expect("a stopped command frees a place");
}

#[test]
fn staging_more_than_4096_commands_keeps_the_first_receipt() {
    let terminals = test_terminals("", &["thread"]);
    let cwd = PathBuf::from("/unused");
    let first = json!({"command":"echo first","request_id":"1"});
    let original = terminals
        .stage("", "thread", cwd.clone(), &first)
        .expect("stage first command");
    original.stop();
    for i in 2..=4097 {
        let args = json!({"command":"echo later","request_id":i.to_string()});
        let entry = terminals
            .stage("", "thread", cwd.clone(), &args)
            .expect("stage later command");
        entry.stop();
    }

    let retry = terminals
        .stage("", "thread", cwd, &first)
        .expect("restore the first receipt");
    let info = retry.info();
    assert!(info.restored);
    assert_eq!(info.id, original.info().id);
    assert_eq!(info.command, "echo first");
    assert_eq!(info.status, "cancelled");
}

#[test]
fn a_stale_retry_cannot_stage_after_session_deletion() {
    let terminals = test_terminals("", &["thread"]);
    let cwd = PathBuf::from("/unused");
    let args = json!({"command":"echo once","request_id":"one"});
    let original = terminals
        .stage("", "thread", cwd.clone(), &args)
        .expect("stage original");
    {
        let mut state = original.state();
        state.info.status = "completed".into();
        original.persist(&state, "exited").expect("record completion");
    }
    terminals.close_thread("thread");
    terminals
        .1
        .as_ref()
        .expect("store")
        .lock()
        .expect("store lock")
        .delete_thread("thread")
        .expect("delete session and its receipts");

    // The caller resolved the session and folder before the delete.
    let error = terminals
        .stage("", "thread", cwd, &args)
        .err()
        .expect("refuse stale retry");
    assert!(error.starts_with("terminal_not_found:"));
}

#[test]
fn staging_requires_a_command_history_store() {
    let terminals = Terminals::default();
    let args = json!({"command":"echo once","request_id":"one"});
    let error = terminals
        .stage("", "thread", PathBuf::from("/unused"), &args)
        .err()
        .expect("refuse to stage without a store");
    assert_eq!(
        error,
        "terminal_history_unavailable: Staging a terminal requires a command history store."
    );
}

#[test]
fn input_requires_the_current_lease_full_access_and_agent_control() {
    let terminals = test_terminals("", &["t"]);
    let entry = terminals
        .stage(
            "",
            "t",
            PathBuf::from("/unused"),
            &json!({"command":"echo x","request_id":"x"}),
        )
        .expect("stage fixture execution");
    let mut state = entry.state();
    state.info.owner = "agent".into();
    state.info.lease = 3;
    let args = json!({"lease":3});
    for mode in [
        PermissionMode::Plan,
        PermissionMode::Default,
        PermissionMode::AcceptEdits,
    ] {
        assert!(agent_write(&state, mode, &args).is_err());
    }
    assert!(agent_write(&state, PermissionMode::Auto, &args).is_ok());
    assert!(agent_write(&state, PermissionMode::BypassPermissions, &args).is_ok());
    state.info.lease = 4;
    assert!(agent_write(&state, PermissionMode::BypassPermissions, &args).is_err());
    state.info.owner = "user".into();
    assert!(agent_write(&state, PermissionMode::BypassPermissions, &json!({"lease":4})).is_err());
    state.info.owner = "agent".into();
    state.info.private = true;
    assert!(agent_write(&state, PermissionMode::BypassPermissions, &json!({"lease":4})).is_err());
}

#[test]
fn cursor_queries_are_found_whole_and_split_across_reads() {
    let mut tail = Vec::new();
    assert_eq!(process::cursor_queries(&mut tail, b"\x1b[6n\x1b[?25l"), 1);
    assert_eq!(process::cursor_queries(&mut tail, b"plain output"), 0);
    assert_eq!(process::cursor_queries(&mut tail, b"a\x1b["), 0);
    assert_eq!(process::cursor_queries(&mut tail, b"6nb\x1b[6n"), 2);
    assert_eq!(process::cursor_queries(&mut tail, b"\x1b"), 0);
    assert_eq!(process::cursor_queries(&mut tail, b"["), 0);
    assert_eq!(process::cursor_queries(&mut tail, b"6"), 0);
    assert_eq!(process::cursor_queries(&mut tail, b"n"), 1);
    assert_eq!(process::cursor_queries(&mut tail, b"\x1b[6m\x1b[16n"), 0);
    assert!(tail.len() <= 3);
}
