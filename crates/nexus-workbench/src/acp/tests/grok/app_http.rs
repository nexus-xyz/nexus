use super::*;
use crate::driver::session_tool_instructions_for;
use crate::harness::ToolNames;
use crate::mcp_servers::AppServers;
use crate::orchestra::{SERVER, Toolsets};

fn driver(tools: Toolsets, resume: bool) -> (Driver, Value, Arc<AtomicBool>) {
    let mut driver = Driver::new(&Start { resume, ..start() }, crate::harness::grok::ACP_PROFILE);
    driver.session_mcp(SessionMcp {
        servers: vec![json!({"name": SERVER, "type": "http"})],
        app_servers: AppServers {
            session_tools: Some(tools),
            ..std::default::Default::default()
        },
        ..std::default::Default::default()
    });
    let discovered = Arc::new(AtomicBool::new(false));
    driver.app_http_discovery(discovered.clone());
    let init = sent(&driver.open())[0]["id"].clone();
    (driver, init, discovered)
}

fn initialize(driver: &mut Driver, id: &Value, http: bool, hooks: bool) -> Vec<Out> {
    let mut agent = json!({"loadSession": true, "mcpCapabilities": {"http": http}});
    if hooks {
        agent["_meta"]["x.ai/hooks"] = json!({"blockingEvents": ["pre_tool_use"], "decisions": ["deny"]});
    }
    driver.read(
        &json!({"jsonrpc": "2.0", "id": id, "result": {
            "authMethods": [{"id": "grok.com"}],
            "agentCapabilities": agent
        }})
        .to_string(),
    )
}

#[test]
fn grok_with_an_older_runtime_opens_without_the_app_server_or_shell_hook() {
    let (mut driver, id, _) = driver(
        Toolsets {
            terminal: true,
            ..std::default::Default::default()
        },
        false,
    );
    let stale = Arc::new(AtomicBool::new(false));
    driver.app_http_capability(AppHttpProbe {
        supported: true,
        version: None,
        stale: stale.clone(),
    });
    let out = initialize(&mut driver, &id, false, false);
    assert!(stale.load(std::sync::atomic::Ordering::Relaxed));
    assert!(out.contains(&Out::AppToolsUnavailable));
    assert_eq!(
        notices(&out),
        ["This Grok version cannot take Nexus's subsession and terminal tools. Update Grok to use them."]
    );
    let open = &sent(&out)[0];
    assert_eq!(open["method"], "session/new");
    assert_eq!(open["params"]["mcpServers"], json!([]));
    assert!(open["params"]["_meta"].get("x.ai/hooks").is_none());
    assert!(
        !open["params"]["_meta"]["rules"]
            .as_str()
            .expect("session rules")
            .contains("terminal_run")
    );
}

#[test]
fn grok_reports_discovery_after_mcp_initialization() {
    for (discovered, terminal, hooks, status) in [
        (
            false,
            true,
            true,
            "Grok's run_terminal_command tool is disabled for this run.",
        ),
        (false, true, false, "Grok can still run commands in its own shell."),
        (false, false, true, "Grok can still run commands in its own shell."),
        (true, true, true, ""),
    ] {
        let (mut driver, id, flag) = driver(
            Toolsets {
                crew: true,
                terminal,
                ..std::default::Default::default()
            },
            false,
        );
        let out = initialize(&mut driver, &id, true, hooks);
        let opened = sent(&out)[0]["id"].clone();
        let out = driver.read(&json!({"jsonrpc":"2.0","id":opened,"result":{"sessionId":SESSION}}).to_string());
        assert!(notices(&out).is_empty());

        flag.store(discovered, std::sync::atomic::Ordering::Release);
        let notification =
            json!({"jsonrpc":"2.0","method":"_x.ai/mcp_initialized","params":{"sessionId":SESSION}}).to_string();
        let out = driver.read(&notification);
        if discovered {
            assert!(notices(&out).is_empty());
        } else {
            assert_eq!(notices(&out).len(), 1);
            assert!(notices(&out)[0].starts_with("Grok has not connected to Nexus's app tools."));
            assert!(notices(&out)[0].ends_with(status));
        }
        assert!(driver.read(&notification).is_empty());
    }
}

#[test]
fn groks_hook_denies_only_native_shell_calls_on_new_and_loaded_sessions() {
    for (resume, terminal) in [(false, true), (true, true), (false, false)] {
        let (mut driver, id, _) = driver(
            Toolsets {
                crew: true,
                terminal,
                ..std::default::Default::default()
            },
            resume,
        );
        let out = initialize(&mut driver, &id, true, true);
        let binding = &sent(&out)[0];
        let meta = &binding["params"]["_meta"];
        assert_eq!(meta.get("x.ai/hooks").is_some(), terminal);
        assert_eq!(meta.get("rules").is_none(), resume);
        answer_open(&mut driver, &binding["id"], Default);
        for (tool, session, denied) in [
            ("run_terminal_cmd", SESSION, terminal),
            ("run_terminal_command", SESSION, terminal),
            ("use_tool", SESSION, false),
            ("run_terminal_command", "different-session", false),
        ] {
            let callback = meta["x.ai/hooks"]["PreToolUse"][0]["hookCallbackIds"][0].clone();
            let out = driver.read(
                &json!({"jsonrpc":"2.0","id":0,"method":"_x.ai/hooks/run","params":{
                    "sessionId":session,"hookCallbackId":callback,"hookEventName":"pre_tool_use","toolName":tool
                }})
                .to_string(),
            );
            let replies = sent(&out);
            assert_eq!(replies[0]["id"], 0);
            if denied {
                assert_eq!(replies[0]["result"]["decision"], "deny");
                assert!(
                    replies[0]["result"]["reason"]
                        .as_str()
                        .expect("reason for denying the shell")
                        .contains("nexus_app__terminal_run")
                );
            } else {
                assert!(replies[0].get("result").is_none());
            }
        }
    }
}

#[test]
fn session_rules_name_only_the_granted_app_toolsets() {
    for (crew, report, terminal) in [(false, false, false), (true, false, false), (false, true, true)] {
        let tools = Toolsets {
            crew,
            report,
            terminal,
            ..std::default::Default::default()
        };
        let rules = session_tool_instructions_for(ToolNames::ServerQualified, Some(tools));
        assert_eq!(rules.contains("nexus_app__start_session"), crew);
        assert_eq!(rules.contains("nexus_app__wait_sessions"), crew);
        assert_eq!(rules.contains("nexus_app__report_to_parent"), report);
        assert_eq!(rules.contains("nexus_app__terminal_run"), terminal);
        assert_eq!(rules.contains("nexus_app__terminal_read"), terminal);
    }
}
