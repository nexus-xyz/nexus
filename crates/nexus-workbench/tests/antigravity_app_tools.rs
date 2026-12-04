//! Antigravity app tools through the Workbench's ACP launch and authenticated MCP server.

mod support;

use std::path::Path;
use std::sync::atomic::Ordering;

use nexus_workbench::NewThread;
use nexus_workbench::event::{Decision, PermissionMode, SessionAgent, Via, WbEvent};
use serde_json::{Value, json};
use support::*;

fn setup_agy(name: &str, version: &str, connect: bool) -> Setup {
    let s = setup_with(name, Default::default(), true, |mut config| {
        config.terminal = true;
        config
    });
    // Each stand-in build needs its own path because the initialize result is cached by binary.
    let binary = Path::new(env!("CARGO_BIN_EXE_fake-agy"));
    let fake = s.root.join(binary.file_name().expect("fixture executable name"));
    std::fs::hard_link(binary, &fake)
        .or_else(|_| std::fs::copy(binary, &fake).map(|_| ()))
        .expect("separate fixture executable");
    *s.host.antigravity_program.lock().expect("fixture program") = Some(fake);
    {
        let mut env = s.host.extra.lock().expect("fixture environment");
        env.insert("FAKE_AGY_VERSION".into(), version.into());
        if connect {
            env.insert("FAKE_AGY_APP_TOOLS".into(), "1".into());
        }
    }
    s
}

async fn start_agy(s: &Setup, mode: PermissionMode, prompt: &str) -> String {
    s.workbench
        .create_thread(NewThread {
            agent: SessionAgent::Antigravity,
            via: Via::Subscription,
            permission_mode: mode,
            orchestration: true,
            ..new_root(&s.project, prompt)
        })
        .await
        .expect("Antigravity session")
        .id
}

fn recorded(s: &Setup, file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(s.host.memory.join(file)).expect("fixture record"))
        .expect("JSON record")
}

#[tokio::test]
async fn antigravity_lists_its_toolsets_and_keeps_its_native_shell() {
    for (name, mode, switch, terminal) in [
        ("agy-app-open", PermissionMode::Default, false, true),
        ("agy-app-sandbox", PermissionMode::Default, true, false),
        ("agy-app-auto-first", PermissionMode::Auto, false, false),
    ] {
        let s = setup_agy(name, "1.5.24", true);
        s.host.antigravity_sandbox.store(switch, Ordering::SeqCst);
        let id = start_agy(&s, mode, "run ls").await;
        let ask = approval(&s.workbench, &id).await;
        s.workbench
            .approve(&id, &ask, Decision::Allow, None, None, None)
            .expect("person approves the native command");
        let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 1).await;
        assert_eq!(recorded(&s, "mcp_servers"), json!([{"name":"nexus_app","type":"http"}]));

        let listed = recorded(&s, "app-tools");
        let tools = listed["tools"].as_array().expect("authenticated tool list");
        let has = |name| tools.iter().any(|tool| tool["name"] == name);
        for name in ["start_session", "message_session", "wait_sessions", "subscribe_session"] {
            assert!(has(name), "{name}");
        }
        for name in ["terminal_run", "terminal_read", "terminal_input"] {
            assert_eq!(has(name), terminal, "{name}");
        }
        let meta = recorded(&s, "session-meta");
        let guidance = meta["antigravity"]["systemPrompt"]["append"]
            .as_str()
            .expect("Antigravity guidance");
        assert!(guidance.contains("wait_sessions") && guidance.contains("viewer link"));
        assert_eq!(guidance.contains("Prefer terminal_run"), terminal);
        assert!(!guidance.contains("nexus_app__terminal_run"));

        let history = s
            .workbench
            .terminal(&id, "list", json!({}), true)
            .await
            .expect("terminal history");
        assert_eq!(history[0]["command"], "ls");
        assert_eq!(history[0]["bypassCode"], "agent_own_shell");
        assert!(
            !events
                .iter()
                .any(|event| matches!(&event.event, WbEvent::Notice { text } if
                    text.contains("has not connected") || text.starts_with(nexus_workbench::terminal::BYPASS_NOTICE)
                ))
        );
        s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(s.root);
    }
}

#[tokio::test]
async fn antigravity_notices_distinguish_an_old_build_from_a_missing_connection() {
    for (version, expected, servers) in [
        ("1.5.23", "Update Antigravity to use them.", json!([])),
        (
            "1.5.24",
            "has not connected to Nexus's app tools. Antigravity can still run commands in its own shell.",
            json!([{"name":"nexus_app","type":"http"}]),
        ),
    ] {
        let s = setup_agy(&format!("agy-app-notice-{version}"), version, false);
        let id = start_agy(&s, PermissionMode::Default, "hello").await;
        let events = answered(&s.workbench, &id, "hello").await;
        assert_eq!(recorded(&s, "mcp_servers"), servers);
        assert!(
            events
                .iter()
                .any(|event| matches!(&event.event, WbEvent::Notice { text } if text.contains(expected)))
        );
        assert!(
            !events.iter().any(
                |event| matches!(&event.event, WbEvent::Notice { text } if text.contains("disabled for this run"))
            )
        );
        s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(s.root);
    }
}

#[tokio::test]
async fn antigravity_passes_its_app_tool_approval_to_the_person() {
    let s = setup_agy("agy-app-approval", "1.5.24", true);
    let id = start_agy(&s, PermissionMode::Default, "list terminal").await;
    let ask = approval(&s.workbench, &id).await;
    assert!(!s.host.memory.join("app-call").exists());

    s.workbench
        .approve(&id, &ask, Decision::Allow, None, None, None)
        .expect("person approves the MCP call");
    let events = wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 1).await;
    assert_eq!(turn_ends(&events), [nexus_workbench::event::TurnStatus::Completed]);
    assert_eq!(recorded(&s, "app-call")["isError"], false);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(s.root);
}
