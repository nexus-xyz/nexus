use super::*;
use crate::mcp_servers::{AppServers, SessionMcp};
use crate::orchestra::Toolsets;
use serde_json::json;
use std::{collections::HashMap, path::PathBuf};

fn tools(terminal: bool) -> SessionMcp {
    SessionMcp {
        servers: vec![
            json!({"name":"nexus"}),
            json!({"name":"nexus_app"}),
            json!({"name":"nexus_browser"}),
        ],
        app_servers: AppServers {
            nexus: true,
            browser: true,
            session_tools: Some(Toolsets {
                terminal,
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn omits_a_custom_server_with_a_reserved_normalized_name_without_nexus_tools() {
    let servers = serde_json::from_value::<Vec<McpServer>>(json!([
        {"name":"nexus-app","command":"fixture"},{"name":"another-app","command":"fixture"},
        {"name":"_nexus","command":"fixture"}
    ]))
    .expect("fixture servers");
    let session = crate::mcp_servers::session(crate::event::SessionAgent::Vibe, &servers, &Values::new())
        .expect("Vibe MCP delivery");
    assert_eq!(session.invalid_names, ["_nexus", "nexus-app"]);
    assert_eq!(
        session.launchable.keys().map(String::as_str).collect::<Vec<_>>(),
        ["another-app"]
    );
}

#[test]
fn has_native_shell_until_the_run_gets_nexus_terminal_tools() {
    let initial = HashMap::from([("vibe_disabled_tools".into(), "[\"example\"]".into())]);
    for terminal in [false, true] {
        let mut env = initial.clone();
        mcp::configure(&mut env, &tools(terminal));
        if terminal {
            assert!(!env.contains_key("vibe_disabled_tools"));
            let disabled: Vec<String> = serde_json::from_str(&env["VIBE_DISABLED_TOOLS"]).expect("disabled tools");
            assert_eq!(disabled, ["bash", "bash_*", "example", "git_bash*", "powershell*"]);
        } else {
            assert_eq!(env["vibe_disabled_tools"], initial["vibe_disabled_tools"]);
            assert!(!env.contains_key("VIBE_DISABLED_TOOLS"));
            let grants: Value = serde_json::from_str(&env["VIBE_TOOLS"]).expect("tool rules");
            assert!(grants.get("nexus_app_terminal_read").is_none());
            assert!(grants.get("nexus_app_terminal_list").is_none());
        }
    }
}

#[test]
fn per_run_approval_settings_preserve_stricter_tool_rules() {
    let mut env = HashMap::from([
        ("vibe_default_approval_policy".into(), "auto-approve".into()),
        ("vibe_bypass_tool_permissions".into(), "true".into()),
        (
            "vibe_tools".into(),
            json!({
                "nexus_app_terminal_run":{"permission":"always","allowlist":["example"]},
                "nexus_browser_browser_tabs":{"permission":"never"},
                "custom_read":{"permission":"ask"},
            })
            .to_string(),
        ),
        ("VIBE_TOOLS".into(), "invalid JSON".into()),
        (
            "vibe_tools__nexus_app_terminal_input__permission".into(),
            "always".into(),
        ),
        (
            "VIBE_TOOLS__nexus_app_terminal_input__allowlist".into(),
            "[\"example\"]".into(),
        ),
        ("VIBE_TOOLS__nexus_app_list_sessions__permission".into(), "ask".into()),
    ]);
    mcp::configure(&mut env, &tools(true));
    assert_eq!(env["VIBE_BYPASS_TOOL_PERMISSIONS"], "false");
    assert_eq!(env["VIBE_DEFAULT_APPROVAL_POLICY"], "smart-approve");
    assert!(env.keys().all(|key| matches!(
        key.as_str(),
        "VIBE_TOOLS" | "VIBE_DEFAULT_APPROVAL_POLICY" | "VIBE_BYPASS_TOOL_PERMISSIONS" | "VIBE_DISABLED_TOOLS"
    )));
    let config: Value = serde_json::from_str(&env["VIBE_TOOLS"]).expect("tool rules");
    assert_eq!(config["custom_read"]["permission"], "ask");
    assert_eq!(config["nexus_browser_browser_tabs"]["permission"], "never");
    assert_eq!(config["nexus_app_list_sessions"]["permission"], "ask");
    assert_eq!(config["nexus_recall"]["permission"], "always");
    assert_eq!(config["nexus_browser_browser_read"]["permission"], "always");
    assert_eq!(config["nexus_app_find_app_action"]["permission"], "always");
    assert_eq!(config["nexus_app_terminal_run"], json!({}));
    for read in ["nexus_app_terminal_read", "nexus_app_terminal_list"] {
        assert_eq!(config[read]["permission"], "always");
    }
    let mut session = tools(true);
    session.servers.push(json!({"name":"nexus_app_terminal-"}));
    let mut colliding = HashMap::new();
    mcp::configure(&mut colliding, &session);
    let grants: Value = serde_json::from_str(&colliding["VIBE_TOOLS"]).expect("tool rules");
    assert!(grants.get("nexus_app_terminal_read").is_none());
    assert_eq!(grants["nexus_recall"]["permission"], "always");
    for tool in [
        "terminal_run",
        "terminal_open",
        "terminal_input",
        "terminal_interrupt",
        "terminal_stop",
        "terminal_request_user",
        "start_session",
        "wait_sessions",
        "do_app_action",
    ] {
        let name = format!("nexus_app_{tool}");
        assert!(config[&name].get("permission").is_none());
    }
}

#[test]
fn each_run_gets_a_read_only_instruction_folder_with_one_file() {
    let root = tempfile::tempdir().expect("test directory");
    let mut env = HashMap::new();
    let first = launch::configure(&mut env, &tools(true), root.path(), Some("project text"), None)
        .expect("project instructions");
    let repeated = launch::configure(&mut env, &tools(true), root.path(), Some("project text"), None)
        .expect("project instructions");
    assert_ne!(first.path(), repeated.path());
    let second = launch::configure(&mut env, &tools(false), root.path(), None, Some("memory text"))
        .expect("memory instructions");
    assert_ne!(first.path(), second.path());
    for directory in [&first, &second] {
        let contents: Vec<_> = directory
            .path()
            .read_dir()
            .expect("run directory")
            .map(|file| file.expect("directory entry").file_name())
            .collect();
        assert_eq!(contents, ["AGENTS.md"]);
        assert!(
            directory
                .path()
                .join("AGENTS.md")
                .metadata()
                .expect("instruction file")
                .permissions()
                .readonly()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                directory.path().metadata().expect("run directory").permissions().mode() & 0o777,
                0o500
            );
            assert_eq!(
                directory
                    .path()
                    .join("AGENTS.md")
                    .metadata()
                    .expect("instruction file")
                    .permissions()
                    .mode()
                    & 0o777,
                0o400
            );
        }
    }
    let text = |directory: &launch::InstructionsDir| {
        std::fs::read_to_string(directory.path().join("AGENTS.md")).expect("instruction text")
    };
    let with_shell = text(&second);
    assert!(with_shell.contains("memory text") && !with_shell.contains("bash` is disabled"));
    let without_shell = text(&first);
    assert!(without_shell.contains("terminal_read") && !without_shell.contains("`watch`"));
    assert!(without_shell.contains("project text") && without_shell.contains("tools.mcp_nexus_app.terminal_run"));
    let path = first.path().to_owned();
    drop(first);
    assert!(!path.exists());
}

#[test]
fn includes_project_instructions_for_each_trust_answer() {
    let tmp = tempfile::tempdir().expect("test directory");
    let root = tmp.path();
    let folder = root.join("worktree");
    std::fs::create_dir(&folder).expect("worktree fixture");
    std::fs::write(root.join("AGENTS.md"), "project").expect("project fixture");
    std::fs::write(folder.join("AGENTS.md"), "worktree").expect("worktree fixture");
    for (trusted, review, expected) in [
        (Some(false), false, Some("worktree")),
        (Some(true), false, Some("worktree")),
        (None, false, Some("worktree")),
        (Some(true), true, Some("project")),
    ] {
        let place = crate::claude_trust::Place {
            trusted,
            root,
            folder: &folder,
            review,
            answers: &Default::default(),
            kept: std::path::Path::new("unused"),
        };
        let project = launch::project_instructions(place, &[]).instructions;
        assert_eq!(project.as_deref(), expected);
        let directory = launch::configure(&mut HashMap::new(), &tools(false), root, project.as_deref(), None)
            .expect("project instructions");
        assert!(
            std::fs::read_to_string(directory.path().join("AGENTS.md"))
                .expect("instruction text")
                .ends_with(expected.expect("project text"))
        );
    }
}

#[cfg(unix)]
#[test]
fn finds_acp_at_each_install_location_and_refuses_vibe_alone() {
    let root = tempfile::tempdir().expect("test directory");
    let cwd = root.path();
    let write = |relative| {
        let path: PathBuf = cwd.join(relative);
        std::fs::create_dir_all(path.parent().expect("fixture parent")).expect("fixture folder");
        crate::process::write_fake_script(&path, "#!/bin/sh\n");
        path
    };
    let vibe = write("install/vibe");
    let linked = cwd.join("vibe");
    std::os::unix::fs::symlink(vibe, &linked).expect("linked Vibe executable");
    let env = HashMap::from([("PATH".into(), "path".into())]);
    assert!(
        nexus_local_agents::agents::vibe_acp_program(&linked, &env, cwd)
            .expect_err("vibe-acp is absent")
            .contains("Update or reinstall")
    );
    let on_path = write("path/vibe-acp");
    assert_eq!(
        nexus_local_agents::agents::vibe_acp_program(&linked, &env, cwd).expect("Vibe ACP path"),
        on_path
    );
    let resolved = write("install/vibe-acp");
    assert_eq!(
        nexus_local_agents::agents::vibe_acp_program(&linked, &env, cwd).expect("Vibe ACP path"),
        resolved
    );
    let beside = write("vibe-acp");
    assert_eq!(
        nexus_local_agents::agents::vibe_acp_program(&linked, &env, cwd).expect("Vibe ACP path"),
        beside
    );
}
