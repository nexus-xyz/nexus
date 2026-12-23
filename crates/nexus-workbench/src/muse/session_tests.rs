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
fn enabled_project_hooks_refuse_both_open_routes() {
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, false);
        let open = opening(&mut d);
        let mut result = opened(":read-only");
        result["admittedSessionMcpServers"] = json!([orchestra::SERVER]);
        let hooks = wires(&reply(&mut d, &open, result)).remove(0);
        assert!(user(&mut d).is_empty());
        assert_refused(
            &reply(
                &mut d,
                &hooks,
                json!({"hooks":[{"handlerKind":"project","enabled":true}]}),
            ),
            ".muse/hooks.json",
        );
    }
}

#[test]
fn resume_cannot_load_a_different_unchecked_folder() {
    let mut d = configured(PermissionMode::Plan, true, false);
    let init = wires(&d.open()).remove(0);
    let init_result = json!({"serverInfo":{"version":"1.5.1"},"schema":{"version":1}});
    let catalog = &wires(&reply(&mut d, &init, init_result))[1];
    let read = &wires(&reply(&mut d, catalog, json!({"servers":[]})))[0];
    assert_refused(
        &reply(&mut d, read, json!({"session":{"workspaceRoot":"/other"}})),
        "saved session folder",
    );
}

#[test]
fn setup_sends_secrets_only_in_the_stdin_server_entry() {
    for resume in [false, true] {
        let mut d = configured(PermissionMode::Plan, resume, false);
        let (spawn, grant) = attach_tools(&mut d, &[], &Values::new(), true);
        assert_eq!(spawn.args, ["serve"]);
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
        let out = read(
            &mut d,
            json!({"jsonrpc":"2.0","id":frame["id"],
                "error":{"code":-32602,"message":format!("bad config {}", grant.token),"data":{"token":grant.token}}
            }),
        );
        assert_refused(&out, "Check its session setup");
        assert!(!format!("{out:?}").contains(&grant.token));
    }
}

#[test]
fn optional_servers_can_fail_without_blocking_the_turn() {
    let mut d = configured(PermissionMode::Plan, false, true);
    let server = McpServer {
        name: "local".into(),
        enabled: true,
        command: Some("sample".into()),
        args: vec![],
        url: None,
        secrets: vec![],
        tool_timeout_sec: None,
        plugin: None,
    };
    let remote = McpServer {
        name: "remote".into(),
        command: None,
        url: Some("https://example.test/mcp".into()),
        secrets: vec!["Authorization".into()],
        ..server.clone()
    };
    let values = Values::from([(
        "remote".into(),
        [("Authorization".into(), "test-credential".into())].into(),
    )]);
    attach_tools(&mut d, &[server, remote], &values, false);
    let open = opening(&mut d);
    let config = &open["params"]["config"];
    assert!(config.get("admitSessionMcpServers").is_none());
    let servers = &config["mcpServers"];
    assert_eq!(servers["local"]["transport"], "stdio");
    assert_eq!(servers["local"]["mode"], "optional");
    assert_eq!(servers["remote"]["transport"], "streamableHttp");
    assert_eq!(servers["remote"]["mode"], "optional");
    assert_eq!(servers["remote"]["headers"]["Authorization"], "test-credential");
    let frame = inventory_request(&mut d, &open, ":read-only");
    assert!(user(&mut d).is_empty());
    let mut rows = inventory("connected", &["report_to_parent"]);
    rows["servers"]
        .as_array_mut()
        .expect("inventory rows")
        .push(json!({"name":"remote","state":"failed","error":"test-credential"}));
    saw_list(&d);
    let output = reply(&mut d, &frame, rows);
    assert_eq!(wires(&output)[0]["method"], "turn/start");
    let Out::Observe(state) = &output[0] else {
        panic!("missing health observation")
    };
    assert!(
        state["mcp"]
            .as_array()
            .expect("connection rows")
            .contains(&json!({"name":"remote","status":"failed"}))
    );
    assert!(!state.to_string().contains("test-credential"));
    let lost = event(&mut d, "mcpServer/forfeited", json!({"server":orchestra::SERVER}));
    assert_eq!(
        lost,
        [Out::Observe(
            json!({"mcpUpdate":{"name":orchestra::SERVER,"status":"disconnected"}})
        )]
    );
}

#[test]
fn nexus_name_collision_refuses_before_sending_session_credentials() {
    let mut d = driver(PermissionMode::Plan);
    let init = wires(&d.open()).remove(0);
    let init_result = json!({"serverInfo":{"version":"1.5.1"},"schema":{"version":1}});
    let catalog = &wires(&reply(&mut d, &init, init_result))[1];
    let result = json!({"servers":[{"name":orchestra::SERVER,"source":"settings"}]});
    assert_refused(&reply(&mut d, catalog, result), "Rename the server in Muse Code");
}

#[test]
fn muse_still_refuses_both_launch_routes() {
    let harness = crate::harness::harness(SessionAgent::Muse);
    for via in [crate::event::Via::Nexus, crate::event::Via::Subscription] {
        assert!(harness.launch_refusal(via, Some("/home/user")).is_err());
    }
    assert!(nexus_agents::Agent::Muse.entry().session.platforms.is_empty());
}
