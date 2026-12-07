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

fn initialize(driver: &mut Driver, id: &Value, http: bool) -> Vec<Out> {
    driver.read(
        &json!({"jsonrpc": "2.0", "id": id, "result": {
            "authMethods": [{"id": "grok.com"}],
            "agentCapabilities": {
                "loadSession": true,
                "mcpCapabilities": {"http": http},
                "_meta": {"x.ai/hooks": {"blockingEvents": ["pre_tool_use"], "decisions": ["deny"]}}
            }
        }})
        .to_string(),
    )
}

fn status(session: &str, name: &str, status: &str) -> String {
    json!({"jsonrpc":"2.0","method":"_x.ai/mcp/server_status","params":{
        "sessionId":session,"name":name,"status":status
    }})
    .to_string()
}

fn terminal() -> Toolsets {
    Toolsets {
        terminal: true,
        ..Toolsets::default()
    }
}

#[test]
fn grok_with_an_older_runtime_opens_without_the_app_server() {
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
    let out = initialize(&mut driver, &id, false);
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
fn grok_buffers_a_named_failure_until_the_matching_session_opens() {
    let (mut driver, init, _) = driver(terminal(), false);
    let out = initialize(&mut driver, &init, true);
    let id = &sent(&out)[0]["id"];
    let failed = status(SESSION, SERVER, "unavailable");
    assert!(driver.read(&failed).is_empty());
    let out = driver.read(&json!({"jsonrpc":"2.0","id":id,"result":{"sessionId":SESSION}}).to_string());
    assert_eq!(
        notices(&out),
        ["Grok has not connected to Nexus's app tools. Grok can still run commands in its own shell."]
    );
    assert!(driver.read(&failed).is_empty());
}

#[test]
fn grok_can_finish_a_prompt_before_the_app_server_reports_ready() {
    let (mut driver, init, flag) = driver(terminal(), false);
    let opened = &sent(&initialize(&mut driver, &init, true))[0]["id"];
    assert!(sent(&driver.prompt("hello".into(), vec![])).is_empty());
    let set = answer_open(&mut driver, opened, Default);
    let prompt = &sent(&driver.read(&reply(&set, None)))[0]["id"];
    let out = driver.read(&json!({"jsonrpc":"2.0","id":prompt,"result":{"stopReason":"end_turn"}}).to_string());
    assert!(notices(&out).is_empty());

    let aggregate = json!({"jsonrpc":"2.0","method":"_x.ai/mcp_initialized","params":{
        "sessionId":SESSION,"mcpToolCount":1
    }})
    .to_string();
    assert!(driver.read(&aggregate).is_empty());
    assert!(driver.read(&status(SESSION, "other-server", "unavailable")).is_empty());
    assert!(driver.read(&status("other-session", SERVER, "unavailable")).is_empty());
    flag.store(true, std::sync::atomic::Ordering::Release);
    assert!(driver.read(&status(SESSION, SERVER, "ready")).is_empty());
    assert!(driver.read(&status(SESSION, SERVER, "unavailable")).is_empty());
}

#[test]
fn grok_keeps_its_shell_on_new_and_loaded_sessions() {
    for resume in [false, true] {
        let (mut driver, init, _) = driver(terminal(), resume);
        let opened = &sent(&initialize(&mut driver, &init, true))[0];
        let meta = &opened["params"]["_meta"];
        assert!(meta.get("x.ai/hooks").is_none());
        assert_eq!(meta.get("rules").is_none(), resume);
        if !resume {
            assert!(
                meta["rules"]
                    .as_str()
                    .expect("rules")
                    .contains("Prefer `nexus_app__terminal_run`")
            );
        }
        answer_open(&mut driver, &opened["id"], Default);
        let out = driver.read(
            &json!({"jsonrpc":"2.0","method":"session/update","params":{"update":{
                "sessionUpdate":"tool_call","toolCallId":"shell","title":"run_terminal_command",
                "rawInput":{"command":"ls"}
            }}})
            .to_string(),
        );
        assert!(
            out.iter()
                .any(|event| matches!(event, Out::Event(WbEvent::Tool { name, input, .. })
            if name == "Bash" && input["command"] == "ls"))
        );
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
        assert_eq!(rules.contains("nexus__remember"), crew);
        assert!(!rules.contains("`remember`"));
        assert_eq!(rules.contains("nexus_app__report_to_parent"), report);
        assert_eq!(rules.contains("nexus_app__terminal_run"), terminal);
        assert_eq!(rules.contains("nexus_app__terminal_read"), terminal);
    }
}
