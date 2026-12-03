use super::*;

const CALL: &str = "call-probe-1";
const OKAY_OUTPUT: &str =
    "pong https://example.invalid/page/art_probe\n{\"page\":{\"id\":\"art_probe\",\"title\":\"Probe\"}}";
const INVALID_NAME: &str = concat!(
    "'ping' is not a valid MCP tool name. Tool names must be qualified as ",
    "`server__tool` (e.g., `linear__save_issue`). Use `search_tool` to discover available tools."
);

fn session_mcp() -> SessionMcp {
    SessionMcp {
        servers: vec![json!({"name":"nexus","command":"/app","args":["--mcp-launch=nexus"],"env":[]})],
        remote: vec!["docs".into()],
        left_out: vec!["local-db".into()],
    }
}

fn update(driver: &mut Driver, update: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0", "method":"session/update", "params":{"sessionId":SESSION,"update":update}
        })
        .to_string(),
    )
}

fn use_tool_meta() -> Value {
    json!({"x.ai/tool":{
        "version":1,"name":"use_tool","kind":"use_tool","namespace":"grok_build","label":"Use Tool","read_only":false,
    }})
}

fn raw_output() -> Value {
    json!({"type":"MCP","tool_name":"ping","server_name":"nexus","output":{"OkayOutput":OKAY_OUTPUT}})
}

#[test]
fn groks_use_tool_events_show_the_qualified_tool_arguments_and_result() {
    let (mut driver, open) = open_with_mcp(Default, false, session_mcp());
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));

    let input = json!({"text":"hi"});
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call","toolCallId":CALL,"title":"use_tool",
            "rawInput":{"tool_name":"nexus__ping","tool_input":input},"_meta":use_tool_meta(),
        }),
    );
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Tool { name, input: args, .. })
        if name == "mcp__nexus__ping" && args == &input))
    );

    let mut call = json!({
        "toolCallId":CALL,"title":"nexus__ping","kind":"other",
        "rawInput":{"variant":"UseTool","tool_name":"nexus__ping","tool_input":input},"_meta":use_tool_meta(),
    });
    let mut notification = call.clone();
    notification["sessionUpdate"] = json!("tool_call_update");
    let out = update(&mut driver, notification);
    assert!(!out.iter().any(|out| matches!(out, Out::Event(WbEvent::Tool { .. }))));

    call["_meta"]["x.ai/requestingSessionId"] = json!(SESSION);
    let approval = json!({
        "jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{
            "sessionId":SESSION,"toolCall":call,"options":[],
        },
    });
    let out = driver.read(&approval.to_string());
    assert!(out.iter().any(
        |out| matches!(out, Out::Event(WbEvent::Approval { tool, input: args, .. })
        if tool == "mcp__nexus__ping" && args == &input)
    ));

    update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call_update","toolCallId":CALL,"title":"use_tool","name":"",
        }),
    );
    let call = driver.calls.get(CALL).expect("the pending call");
    assert_eq!(
        Driver::shown_as(call, &driver.profile),
        ("mcp__nexus__ping".into(), input)
    );

    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call_update","toolCallId":CALL,"status":"completed","rawOutput":raw_output(),
        }),
    );
    assert!(out.iter().any(
        |out| matches!(out, Out::Event(WbEvent::ToolResult { output, is_error:false, .. })
        if output == "pong https://example.invalid/page/art_probe")
    ));
}

#[test]
fn grok_keeps_page_tool_output_as_plain_text() {
    let (mut driver, open) = open_with_mcp(Default, false, session_mcp());
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
    let text = "Published Draft.\nView it: https://example.invalid/a/pag_draft";
    let page = json!({"page":{"id":"pag_draft","title":"Draft"}});
    let pretty = serde_json::to_string_pretty(&page).expect("a pretty page answer");
    for (id, okay, expected) in [
        ("viewer", format!("{text}\n{page}"), text),
        ("create", pretty.clone(), pretty.as_str()),
    ] {
        let out = update(
            &mut driver,
            json!({
                "sessionUpdate":"tool_call","toolCallId":id,"title":"nexus__createPage","kind":"other",
                "status":"completed",
                "rawOutput":{"type":"MCP","tool_name":"createPage","server_name":"nexus","output":{"OkayOutput":okay}},
            }),
        );
        assert!(out.iter().any(
            |out| matches!(out, Out::Event(WbEvent::ToolResult { output, is_error:false, .. })
            if output == expected)
        ));
    }
}

#[test]
fn groks_failed_unqualified_call_shows_its_error_message() {
    let (mut driver, open) = open_with_mcp(Default, false, session_mcp());
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));

    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call","toolCallId":CALL,"title":"use_tool",
            "rawInput":{"tool_name":"ping","tool_input":{"text":"hi"}},"_meta":use_tool_meta(),
        }),
    );
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Tool { name, .. }) if name == "use_tool"))
    );
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call_update","toolCallId":CALL,"status":"failed",
            "rawOutput":{"error":"tool_execution_failed","message":INVALID_NAME},
            "content":[{"type":"content","content":{"type":"text","text":format!("Tool failed: {INVALID_NAME}")}}],
        }),
    );
    assert!(out.iter().any(
        |out| matches!(out, Out::Event(WbEvent::ToolResult { output, is_error:true, .. })
        if output == INVALID_NAME)
    ));
}

#[test]
fn grok_loads_servers_again_without_relogging_a_replayed_mcp_call() {
    let (mut driver, load) = open_with_mcp(Default, true, session_mcp());
    assert_eq!(load["params"]["mcpServers"], json!(session_mcp().servers));
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call","toolCallId":CALL,"title":"nexus__ping","kind":"other","status":"completed",
            "rawInput":{"variant":"UseTool","tool_name":"nexus__ping","tool_input":{"text":"hi"}},"rawOutput":raw_output(),
        }),
    );
    assert!(out.is_empty(), "{out:?}");
    let id = answer_open(&mut driver, &load["id"], Default);
    driver.read(&reply(&id, None));
    assert!(!driver.calls.contains_key(CALL));
}

#[test]
fn grok_announces_skipped_servers_on_new_but_not_on_load() {
    let (mut driver, new) = open_with_mcp(Default, false, session_mcp());
    assert_eq!(new["params"]["mcpServers"], json!(session_mcp().servers));
    let out = driver.read(&json!({"jsonrpc":"2.0","id":new["id"],"result":{"sessionId":SESSION}}).to_string());
    assert_eq!(
        notices(&out),
        [
            "Grok sessions in Nexus take only local MCP servers. Skipped: docs. \
         To use one, add it in Settings as a Local command.",
            "These MCP servers did not start in this session: local-db. Start the session again to try them again.",
        ]
    );

    let (mut resumed, load) = open_with_mcp(Default, true, session_mcp());
    let out = resumed.read(&json!({"jsonrpc":"2.0","id":load["id"],"result":{"sessionId":SESSION}}).to_string());
    assert!(notices(&out).is_empty());
}

#[test]
fn grok_keeps_execute_calls_as_shell_commands() {
    let mut mcp = session_mcp();
    mcp.servers.push(json!({"name":"db"}));
    let (mut driver, open) = open_with_mcp(Default, false, mcp);
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
    for (id, title) in [("execute-1", "db__migrate --dry-run"), ("execute-2", "db__migrate")] {
        let first = update(
            &mut driver,
            json!({
                "sessionUpdate":"tool_call","toolCallId":id,"title":title,
            }),
        );
        assert!(!first.iter().any(|out| matches!(out, Out::Event(WbEvent::Tool { .. }))));
        let out = update(
            &mut driver,
            json!({
                "sessionUpdate":"tool_call_update","toolCallId":id,"kind":"execute",
            }),
        );
        assert!(
            out.iter()
                .any(|out| matches!(out, Out::Event(WbEvent::Tool { name, input, .. })
            if name == "Bash" && input["command"] == title))
        );
    }
}

#[test]
fn grok_displays_a_title_only_call_when_its_turn_ends() {
    let (mut driver, open) = open_with_mcp(Default, false, session_mcp());
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
    let prompt = sent(&driver.prompt("Migrate the database".into(), Vec::new()));
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call","toolCallId":CALL,"title":"db__migrate",
        }),
    );
    assert!(!out.iter().any(|out| matches!(out, Out::Event(WbEvent::Tool { .. }))));

    let out = driver.read(
        &json!({
            "jsonrpc":"2.0","id":prompt[0]["id"],"result":{"stopReason":"end_turn"},
        })
        .to_string(),
    );
    let row = out
        .iter()
        .position(|out| {
            matches!(out, Out::Event(WbEvent::Tool { id, name, .. })
        if id == CALL && name == "db__migrate")
        })
        .expect("the title-only tool row");
    let end = out
        .iter()
        .position(|out| matches!(out, Out::Result { .. }))
        .expect("the end of the turn");
    assert!(row < end);
}

#[test]
fn groks_own_browser_tool_reaches_routing_with_empty_arguments() {
    let (mut driver, open) = open_with_mcp(Default, false, session_mcp());
    let id = answer_open(&mut driver, &open["id"], Default);
    driver.read(&reply(&id, None));
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate":"tool_call","toolCallId":CALL,"title":"playwright__browser_tabs","kind":"read",
            "rawInput":{"variant":"UseTool","tool_name":"playwright__browser_tabs"},
        }),
    );
    assert!(out.iter().any(|out| matches!(out, Out::Event(WbEvent::Tool { name, input, .. })
        if name == "mcp__playwright__browser_tabs" && crate::browser_routing::outside_tool(name) && input == &json!({}))));
}

#[test]
fn groks_session_new_rules_name_qualified_nexus_tools_and_omit_the_shared_terminal() {
    let (_, new) = open(Default, false);
    let rules = new["params"]["_meta"]["rules"].as_str().expect("Grok's session rules");
    for name in [
        "nexus__createPage",
        "nexus__writePageVersion",
        "nexus__getPageSource",
        "nexus__getPage",
        "nexus__getDesignSystem",
        "nexus__checkPage",
        "nexus_browser__browser_open",
        "nexus_browser__browser_bypass",
    ] {
        assert!(rules.contains(name), "{name}");
    }
    for wrong in [
        "`createPage`",
        "`writePageVersion`",
        "call browser_bypass",
        "terminal_run",
        "nexus__nexus__",
        "nexus_browser__nexus_browser__",
    ] {
        assert!(!rules.contains(wrong), "{wrong}");
    }
    assert!(rules.contains("Pass the full `server__tool` name to use_tool."));
}
