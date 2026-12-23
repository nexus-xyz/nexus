use super::*;

fn assert_refused(out: &[Out], message: &str) {
    assert!(out.contains(&Out::Close), "{out:?}");
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Error { text, .. })
        if text.contains(message))),
        "{out:?}"
    );
    assert!(wires(out).is_empty());
    assert!(!out.iter().any(|out| matches!(out, Out::Init { .. })));
}

#[test]
fn inventory_gates_both_start_and_resume() {
    for resume in [false, true] {
        for rows in [
            json!({"servers":[]}),
            inventory("withheld", &[]),
            inventory("failed", &[]),
            inventory("connected", &[]),
            inventory("connected", &["report_to_parent"]),
        ] {
            let mut d = configured(PermissionMode::Plan, resume, false);
            let open = opening(&mut d);
            assert!(user(&mut d).is_empty());
            let frame = inventory_request(&mut d, &open, ":read-only");
            saw_list(&d);
            assert_refused(&reply(&mut d, &frame, rows), "could not connect to the Nexus tools");
            assert!(user(&mut d).is_empty());
        }

        let mut d = configured(PermissionMode::Plan, resume, true);
        saw_list(&d);
        let open = opening(&mut d);
        let frame = inventory_request(&mut d, &open, ":read-only");
        assert!(user(&mut d).is_empty());
        assert_refused(
            &reply(&mut d, &frame, inventory("connected", &["terminal_run"])),
            "could not connect to the Nexus tools",
        );

        let mut d = configured(PermissionMode::Plan, resume, true);
        let open = opening(&mut d);
        let frame = inventory_request(&mut d, &open, ":read-only");
        assert!(user(&mut d).is_empty());
        assert_eq!(wires(&connected(&mut d, &frame))[0]["method"], "turn/start");
    }
}

#[tokio::test(start_paused = true)]
async fn startup_retries_slow_inventory_until_an_absolute_deadline() {
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, false);
        let open = opening(&mut d);
        let inventory_frame = inventory_request(&mut d, &open, ":read-only");
        assert!(user(&mut d).is_empty());
        let pending = reply(&mut d, &inventory_frame, inventory("starting", &[]));
        assert!(wires(&pending).is_empty());
        let wake = d.wake_at(tokio::time::Instant::now()).expect("inventory retry");
        tokio::time::sleep_until(wake).await;
        assert_eq!(wires(&d.quiet())[0]["method"], session::INVENTORY);
        let deadline = d.wake_at(tokio::time::Instant::now()).expect("startup deadline");
        tokio::time::sleep_until(deadline).await;
        assert_refused(&d.quiet(), "within 15 seconds");
        assert!(user(&mut d).is_empty());
    }
}

#[test]
fn denied_or_ignored_admission_refuses_with_no_retry() {
    for resume in [false, true] {
        for error in [
            json!({"kind":"commandRejected", "reason":"session_mcp_admission_unserved"}),
            json!({"kind":"experimentalRequired"}),
        ] {
            let mut d = configured(PermissionMode::Plan, resume, false);
            let open = opening(&mut d);
            let out = read(
                &mut d,
                json!({"jsonrpc":"2.0","id":open["id"],"error":{
                    "code":-32602,"data":error,"message":"unknown option"
                }}),
            );
            assert_refused(&out, "Trust the project in Nexus, or update Muse Code and Nexus.");
        }
        for echo in [Value::Null, json!(["other"])] {
            let mut d = configured(PermissionMode::Plan, resume, false);
            let open = opening(&mut d);
            let mut result = opened(":read-only");
            if !echo.is_null() {
                result["admittedSessionMcpServers"] = echo;
            }
            assert_refused(&reply(&mut d, &open, result), "did not admit the Nexus tools");
        }
    }
}

#[test]
fn project_hooks_added_after_spawn_refuse_both_open_routes() {
    let fixture = tempfile::tempdir().expect("project");
    let cwd = fixture.path().canonicalize().expect("absolute folder");
    let config = cwd.join("config");
    let profile = config.join("muse");
    let hooks = cwd.join(".muse/hooks.json");
    std::fs::create_dir_all(&profile).expect("Muse profile");
    std::fs::create_dir(cwd.join(".muse")).expect("project settings folder");
    std::fs::write(
        profile.join("trust.json"),
        json!({
            "schema_version":1,"projects":{(cwd.to_string_lossy().into_owned()):{"decision":"trusted"}}
        })
        .to_string(),
    )
    .expect("saved trust");
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, false);
        d.cwd = cwd.to_string_lossy().into_owned();
        let check = ProjectCheck::new(
            crate::muse::ProjectTrust::Limited,
            cwd.clone(),
            &HashMap::from([("XDG_CONFIG_HOME".into(), config.to_string_lossy().into_owned())]),
        );
        check.check().expect("pre-spawn check");
        d.project_trusted(check);
        let open = opening(&mut d);
        assert!(user(&mut d).is_empty());
        std::fs::write(&hooks, "{}").expect("late hook file");
        let mut result = opened(":read-only");
        result["admittedSessionMcpServers"] = json!([orchestra::SERVER]);
        assert_refused(&reply(&mut d, &open, result), "hooks.json");
        assert!(user(&mut d).is_empty());
        std::fs::remove_file(&hooks).expect("reset fixture");
    }
}

#[test]
fn start_reports_the_server_reason_and_does_not_send_the_prompt() {
    let mut d = configured(PermissionMode::Plan, false, false);
    let open = opening(&mut d);
    let out = read(
        &mut d,
        json!({"jsonrpc":"2.0","id":open["id"],"error":{
            "code":-32602,"message":"Workspace refused by the server"
        }}),
    );
    assert_refused(
        &out,
        "Muse Code could not start the session. Workspace refused by the server",
    );
    assert!(user(&mut d).is_empty());
}

#[test]
fn resume_reasserts_a_moved_folder_and_propagates_refusal() {
    for trusted in [false, true] {
        let mut d = configured(PermissionMode::Plan, true, trusted);
        assert!(opening(&mut d)["params"].get("workspaceRoot").is_none());
        let mut moved = configured(PermissionMode::Plan, true, trusted);
        let frame = opening_at(&mut moved, "/original-folder");
        assert_eq!(frame["params"]["workspaceRoot"], moved.cwd);
        let out = read(
            &mut moved,
            json!({"jsonrpc":"2.0","id":frame["id"],"error":{
                "code":-32602,"message":"Workspace override refused"
            }}),
        );
        assert_refused(&out, "Workspace override refused");
    }
}

#[test]
fn setup_sends_required_tools_and_memory_in_the_session_entry() {
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, false);
        let (spawn, grant) = attach_tools(&mut d, &[], &Values::new(), true);
        assert!(
            spawn
                .args
                .iter()
                .chain(spawn.env.values())
                .all(|value| !value.contains(&grant.token))
        );
        d.startup_instructions(StartupInstructions::Memory("MEMORY_NOTE".into()));
        let frame = opening(&mut d);
        let config = &frame["params"]["config"];
        assert_eq!(config["admitSessionMcpServers"], true);
        let entry = &config["mcpServers"][orchestra::SERVER];
        assert_eq!(entry["transport"], "streamableHttp");
        assert_eq!(entry["mode"], "required");
        assert_eq!(entry["toolTimeoutSec"], orchestra::TOOL_TIMEOUT.as_secs());
        assert_eq!(entry["headers"]["Authorization"], format!("Bearer {}", grant.token));
        let text = config["developerPrompt"].as_str().expect("developer instructions");
        assert_eq!(text.matches("MEMORY_NOTE").count(), 1);
        assert!(text.contains("mcp__nexus_app__terminal_run"));
    }
}

#[test]
fn optional_servers_can_fail_without_blocking_the_turn() {
    let mut d = configured(PermissionMode::Plan, false, true);
    let server = McpServer {
        tool_timeout_sec: Some(600),
        ..local_server()
    };
    let remote = McpServer {
        name: "remote".into(),
        command: None,
        url: Some("https://example.test/mcp".into()),
        secrets: vec!["Authorization".into(), "X-Flag".into()],
        tool_timeout_sec: None,
        ..server.clone()
    };
    let headers = [
        ("Authorization".into(), "Bearer test-credential".into()),
        ("X-Flag".into(), "1".into()),
    ];
    let values = Values::from([("remote".into(), headers.into())]);
    let configured = [server, remote];
    let acp = mcp_servers::session(SessionAgent::Antigravity, &configured, &values).expect("ACP servers");
    let delivered = mcp_servers::session_entries("nexus", "127.0.0.1:42", "launcher-token", &acp);
    let acp_entry = &delivered.servers[0];
    assert_eq!(acp_entry["name"], "local");
    assert!(acp_entry.get("toolTimeoutSec").is_none());

    attach_tools(&mut d, &configured, &values, false);
    let open = opening(&mut d);
    let config = &open["params"]["config"];
    assert!(config.get("admitSessionMcpServers").is_none());
    let servers = &config["mcpServers"];
    assert_eq!(servers["local"]["transport"], "stdio");
    assert_eq!(servers["local"]["mode"], "optional");
    assert_eq!(servers["local"]["toolTimeoutSec"], 600);
    assert_eq!(servers["remote"]["transport"], "streamableHttp");
    assert_eq!(servers["remote"]["mode"], "optional");
    assert!(servers["remote"].get("toolTimeoutSec").is_none());
    assert_eq!(servers["remote"]["headers"]["Authorization"], "Bearer test-credential");
    let frame = inventory_request(&mut d, &open, ":read-only");
    assert!(user(&mut d).is_empty());
    let mut rows = inventory("connected", &["report_to_parent"]);
    rows["servers"]
        .as_array_mut()
        .expect("inventory rows")
        .push(json!({"name":"remote","state":"failed","error":"test-credential"}));
    saw_list(&d);
    let output = reply(&mut d, &frame, rows);
    let turn = &wires(&output)[0];
    assert_eq!(turn["method"], "turn/start");
    assert_eq!(turn["params"]["sessionId"], SID);
    let health = json!({"mcp":[
        {"name":orchestra::SERVER,"status":"connected"},
        {"name":"remote","status":"failed"},
        {"name":"local","status":"failed"},
    ]});
    assert_eq!(output[0], Out::Observe(health));
    let lost = event(&mut d, "mcpServer/forfeited", json!({"server":"local"}));
    assert_eq!(
        lost,
        [Out::Observe(
            json!({"mcpUpdate":{"name":"local","status":"disconnected"}})
        )]
    );
    let error = json!({"code":-32602,"message":"Request failed for test-credential"});
    let out = read(&mut d, json!({"jsonrpc":"2.0","id":turn["id"],"error":error}));
    assert!(format!("{out:?}").contains("Request failed for [redacted]"));
    assert!(!format!("{out:?}").contains("test-credential"));
}

fn local_server() -> McpServer {
    McpServer {
        name: "local".into(),
        enabled: true,
        command: Some("sample".into()),
        args: vec![],
        url: None,
        secrets: vec![],
        tool_timeout_sec: None,
        plugin: None,
    }
}

#[test]
fn a_session_server_name_collision_refuses_both_routes() {
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, true);
        attach_tools(&mut d, &[local_server()], &Values::new(), false);
        let open = opening(&mut d);
        let out = read(
            &mut d,
            json!({"jsonrpc":"2.0","id":open["id"],"error":{
                "code":-32602,"message":"name conflict","data":{"reason":"session_mcp_name_conflict"}
            }}),
        );
        assert_refused(&out, "Nexus sent these MCP servers: local, nexus_app.");
        assert_refused(&out, "turn it off in Nexus");
    }
}

#[test]
fn a_run_without_a_nexus_grant_can_open_and_reports_skipped_servers() {
    let mut d = configured(PermissionMode::Plan, false, false);
    d.session_mcp(mcp_servers::SessionMcp {
        remote: vec!["remote".into()],
        invalid_names: vec!["nexus".into()],
        left_out: vec!["local".into()],
        ..Default::default()
    });
    let frame = opening(&mut d);
    assert!(frame["params"]["config"].get("admitSessionMcpServers").is_none());
    user(&mut d);
    let out = reply(&mut d, &frame, opened(":read-only"));
    assert_eq!(wires(&out)[0]["method"], "turn/start");
    for text in ["Skipped: remote", "nexus (reserved name)", "local"] {
        assert!(
            out.iter().any(
                |event| matches!(event, Out::Event(WbEvent::Notice { text: notice, .. }) if notice.contains(text))
            )
        );
    }
}

#[test]
fn stderr_redacts_the_launcher_credential_across_reads() {
    let mut d = driver(PermissionMode::Plan);
    attach_tools(&mut d, &[local_server()], &Values::new(), false);
    let mut pending = Vec::new();
    let mut read = |bytes: &[u8], eof| d.redactor.stderr(&mut pending, bytes, eof);
    assert_eq!(read(b"before laun", false), b"before ");
    assert_eq!(read(b"cher-token after laun", false), b"[redacted] after ");
    assert_eq!(read(b"", true), b"laun");
}

#[tokio::test(start_paused = true)]
async fn waiting_for_initialize_has_a_deadline_from_child_start() {
    let mut d = configured(PermissionMode::Plan, false, false);
    assert_eq!(wires(&d.open())[0]["method"], "initialize");
    assert!(d.wake_at(tokio::time::Instant::now()).is_none());
    d.child_ready();
    let deadline = d.wake_at(tokio::time::Instant::now()).expect("initialize deadline");
    tokio::time::sleep_until(deadline).await;
    assert_refused(&d.quiet(), "within 15 seconds");
}
